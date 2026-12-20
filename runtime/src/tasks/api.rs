use super::*;
impl Vm {
    pub(crate) fn future_field(&mut self, task: &V, name: &str) -> Py<Option<V>> {
        let callbacks = {
            let state = future(task).borrow();
            match name {
                "_fut_waiter" if state.task => return Ok(Some(state.waiting.clone())),
                "_must_cancel" if state.task => return Ok(Some(V::bool(state.must_cancel))),
                "_state" => {
                    return Ok(Some(V::str(if state.cancelled {
                        "CANCELLED"
                    } else if state.outcome.is_some() {
                        "FINISHED"
                    } else {
                        "PENDING"
                    })));
                }
                "_loop" => return Ok(Some(state.loop_ref.clone())),
                "_asyncio_future_blocking" => return Ok(Some(V::bool(state.blocking))),
                "_source_traceback" => return Ok(Some(state.source.clone())),
                "_cancel_message" => return Ok(Some(state.message.clone())),
                "_log_traceback" => return Ok(Some(V::bool(state.log_error))),
                "_log_destroy_pending" if state.task => {
                    return Ok(Some(V::bool(state.log_pending)));
                }
                "_result" => {
                    return Ok(Some(
                        state
                            .outcome
                            .as_ref()
                            .and_then(|v| v.as_ref().ok())
                            .cloned()
                            .unwrap_or_default(),
                    ));
                }
                "_exception" => {
                    return Ok(Some(
                        state
                            .outcome
                            .as_ref()
                            .and_then(|v| v.as_ref().err())
                            .cloned()
                            .unwrap_or_default(),
                    ));
                }
                "_coro" if state.task => return Ok(Some(state.coro.clone())),
                "_callbacks" => state.callbacks.clone(),
                _ => return Ok(None),
            }
        };
        if callbacks.is_empty() {
            return Ok(Some(V::NONE));
        }
        let records = callbacks
            .into_iter()
            .map(|(handler, context)| V::tuple(vec![handler, context]))
            .collect();
        Ok(Some(V::list(records)))
    }

    pub fn future_method(&mut self, o: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        if future(o).borrow().task && matches!(n, "set_result" | "set_exception") {
            return Err(err(
                "RuntimeError",
                format!("Task does not support {n} operation"),
            ));
        }
        if n == "__init__" {
            return self.initialize_future(o, args, kw);
        }
        let loop_ref = future(o).borrow().loop_ref.clone();
        if loop_ref.is_none() {
            return match n {
                "get_context" => ok(),
                "done" | "cancelled" => Ok(V::FALSE),
                "result" | "exception" => Err(err("InvalidStateError", "Result is not set.")),
                _ => Err(err("RuntimeError", "Future object is not initialized.")),
            };
        }
        self.future_op(o, n, args, kw)
    }
    pub(crate) fn future_op(&mut self, o: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        if matches!(n, "get_stack" | "print_stack") {
            arity(n, args, 0, 0)?;
            if n == "get_stack" {
                keywords(n, kw, &["limit"])?;
            } else {
                keywords(n, kw, &["limit", "file"])?;
            }
            let limit = kw.get("limit").cloned().unwrap_or_default();
            let base = self.import("asyncio.base_tasks")?;
            if n == "get_stack" {
                return self.call_method(&base, "_task_get_stack", &[o.clone(), limit]);
            }
            let file = kw.get("file").cloned().unwrap_or_default();
            return self.call_method(&base, "_task_print_stack", &[o.clone(), limit, file]);
        }
        if n == "cancel" {
            keywords(n, kw, &["msg"])?;
        } else if n == "add_done_callback" {
            keywords(n, kw, &["context"])?;
        } else {
            no_kw(n, kw)?;
        }
        match n {
            "cancel" => {
                arity(n, args, 0, 1)?;
                Ok(V::bool(self.cancel_task(
                    o,
                    args.first().or_else(|| kw.get("msg")).unwrap_or(&V::NONE),
                )?))
            }
            "set_result" | "set_exception" => {
                arity(n, args, 1, 1)?;
                if done(o) {
                    return Err(err("InvalidStateError", "invalid state"));
                }
                let out = if n == "set_exception" {
                    let exc = self.exception(&args[0])?;
                    if done(o) {
                        return Err(err("InvalidStateError", "invalid state"));
                    }
                    if exc.is_err("StopIteration") {
                        let wrapped = err(
                            "RuntimeError",
                            "StopIteration interacts badly with generators and cannot be raised into a Future",
                        );
                        let f = wrapped.fault().unwrap();
                        f.cause.replace(exc.clone());
                        f.context.replace(exc);
                        f.suppress.set(true);
                        Err(wrapped)
                    } else {
                        Err(exc)
                    }
                } else {
                    Ok(args[0].clone())
                };
                self.finish(o, out)?;
                ok()
            }
            "set_name" => {
                arity(n, args, 1, 1)?;
                let name = self.string(&args[0])?;
                future(o).borrow_mut().name = name;
                ok()
            }
            "add_done_callback" | "remove_done_callback" => {
                arity(n, args, 1, 1)?;
                if n.starts_with("remove") {
                    let snapshot = future(o)
                        .borrow()
                        .callbacks
                        .iter()
                        .map(|(f, _)| f.clone())
                        .collect::<Vec<_>>();
                    let mut remove = HashSet::new();
                    for cb in snapshot {
                        if cb.identical(&args[0]) || self.equal(&cb, &args[0])? {
                            remove.insert(cb.id());
                        }
                    }
                    let mut t = future(o).borrow_mut();
                    let count = t.callbacks.len();
                    t.callbacks.retain(|(cb, _)| !remove.contains(&cb.id()));
                    return Ok(V::int((count - t.callbacks.len()) as i64));
                }
                let context = if let Some(context) = kw.get("context") {
                    context.clone()
                } else {
                    let module = self.import("contextvars")?;
                    self.call_method(&module, "copy_context", &[])?
                };
                if done(o) {
                    self.schedule_done_callback(o, &args[0], context)?
                } else {
                    future(o)
                        .borrow_mut()
                        .callbacks
                        .push((args[0].clone(), context))
                }
                ok()
            }
            _ => {
                arity(n, args, 0, 0)?;
                match n {
                    "_make_cancelled_error" => Ok(if cancelled(o) {
                        result(o).unwrap_err()
                    } else {
                        cancelled_exception(&future(o).borrow().message)
                    }),
                    "result" => result(o),
                    "exception" => match result(o) {
                        Ok(_) => ok(),
                        Err(e) if done(o) && !cancelled(o) => Ok(e),
                        Err(e) => Err(e),
                    },
                    "done" => Ok(V::bool(done(o))),
                    "cancelled" => Ok(V::bool(cancelled(o))),
                    "cancelling" => Ok(V::int(future(o).borrow().cancellations as i64)),
                    "uncancel" => {
                        let mut t = future(o).borrow_mut();
                        t.cancellations = t.cancellations.saturating_sub(1);
                        if t.cancellations == 0 {
                            t.must_cancel = false;
                        }
                        Ok(V::int(t.cancellations as i64))
                    }
                    "get_coro" => Ok(future(o).borrow().coro.clone()),
                    "get_name" => Ok(V::str(&future(o).borrow().name)),
                    "get_loop" => Ok(future(o).borrow().loop_ref.clone()),
                    "get_context" => Ok(future(o).borrow().context_obj.clone()),
                    "__await__" | "__iter__" => self.future_iterator(o),
                    _ => Err(attr_error(o, n)),
                }
            }
        }
    }
    pub fn awaited_by(&mut self, o: &V) -> Py {
        let waiters = future(o)
            .borrow()
            .awaited_by
            .iter()
            .filter_map(|w| w.upgrade().map(V::from_rc))
            .collect::<Vec<_>>();
        if waiters.is_empty() {
            return ok();
        }
        let result = V::set(true);
        for t in waiters {
            self.put_item(&result, &t, &V::NONE)?;
        }
        Ok(result)
    }
    pub fn async_builtin(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        match n {
            "task_step" | "task_wakeup" => self.task_callback(n, args, kw),
            "_get_running_loop" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                Ok(self.running_loop().unwrap_or_default())
            }
            "_set_running_loop" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                self.scheduler.event_loop = args[0].clone();
                ok()
            }
            "_register_task"
            | "_register_eager_task"
            | "_unregister_task"
            | "_unregister_eager_task"
            | "_enter_task"
            | "_leave_task"
            | "_swap_current_task" => {
                let module = self.import("asyncio.tasks")?;
                let callback = self.get_attr(&module, &format!("_py{n}"))?;
                self.call(&callback, args, kw)
            }
            "get_event_loop" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                self.resolve_loop()
            }
            "Task" | "Future" | "create_task" | "ensure_future" => {
                if n == "ensure_future"
                    && args.len() == 1
                    && matches!(args[0].storage().obj(), Some(Obj::Future(_)))
                {
                    if let Some(l) = kw.get("loop").filter(|l| !l.is_none())
                        && !l.identical(&future(&args[0]).borrow().loop_ref)
                    {
                        return Err(value_error(
                            "The future belongs to a different loop than the one specified as the loop argument",
                        ));
                    }
                    return Ok(args[0].clone());
                }
                let obj = empty_future(n != "Future");
                self.initialize_future(&obj, args, kw)?;
                Ok(obj)
            }
            "current_task" | "all_tasks" => {
                let [specified] = named(n, args, kw, ["loop"], 0)?;
                let event_loop = if let Some(l) = specified.filter(|l| !l.is_none()) {
                    l.clone()
                } else {
                    self.running_loop()?
                };
                let module = self.import("asyncio.tasks")?;
                let others = self.call_method(
                    &module,
                    &format!("_py_{n}"),
                    std::slice::from_ref(&event_loop),
                )?;
                if n == "current_task" {
                    return Ok(
                        if others.is_none() && self.scheduler.event_loop.identical(&event_loop) {
                            self.scheduler.current.clone()
                        } else {
                            others
                        },
                    );
                }
                self.scheduler.tasks.retain(|w| w.strong_count() != 0);
                for task in self
                    .scheduler
                    .tasks
                    .clone()
                    .into_iter()
                    .filter_map(|w| w.upgrade().map(V::from_rc))
                {
                    if !done(&task) && future(&task).borrow().loop_ref.identical(&event_loop) {
                        self.put_item(&others, &task, &V::NONE)?;
                    }
                }
                Ok(others)
            }
            _ => self.async_op(n, args, kw),
        }
    }
    pub(super) fn async_op(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        match n {
            "future_add_to_awaited_by" | "future_discard_from_awaited_by" => {
                arity(n, args, 2, 2)?;
                if matches!(args[0].storage().obj(), Some(Obj::Future(_)))
                    && matches!(args[1].storage().obj(), Some(Obj::Future(_)))
                {
                    let waiter = args[1].downgrade();
                    let mut f = future(&args[0]).borrow_mut();
                    f.awaited_by
                        .retain(|w| w.strong_count() != 0 && !w.ptr_eq(&waiter));
                    if n == "future_add_to_awaited_by" {
                        f.awaited_by.push(waiter);
                    }
                }
                ok()
            }
            "get_running_loop" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                self.running_loop()
            }
            "isfuture" | "iscoroutine" => {
                arity(n, args, 1, 1)?;
                Ok(V::bool(if n == "isfuture" {
                    matches!(args[0].storage().obj(), Some(Obj::Future(_)))
                } else {
                    coroutine(&args[0])
                }))
            }
            _ => Err(unsupported(format!("asyncio.{n}"))),
        }
    }
}
