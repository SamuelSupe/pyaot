//! Task continuations run through the public loop callbacks. This keeps
//! overridden call_soon, Future subclasses and alternate loop clocks visible.
use super::*;

impl Vm {
    pub(super) fn enqueue_step(&mut self, task: &V, exc: Option<V>, eager: bool) -> Py<()> {
        let (ctx, owner) = {
            let s = future(task).borrow();
            (s.context_obj.clone(), s.loop_ref.clone())
        };
        let mut args = vec![V::bound(V::native("asyncio.task_step"), task.clone())];
        args.extend(exc);
        if eager {
            self.call_method(&ctx, "run", &args)?;
            if done(task) {
                future(task).borrow_mut().coro = V::NONE;
            }
        } else {
            let schedule = self.get_attr(&owner, "call_soon")?;
            let mut kw = Kw::new();
            kw.insert("context".into(), ctx);
            self.call(&schedule, &args, &kw)?;
        }
        Ok(())
    }
    pub(super) fn task_callback(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        arity(n, args, if n == "task_wakeup" { 2 } else { 1 }, 2)?;
        let task = &args[0];
        if !matches!(task.storage().obj(),Some(Obj::Future(f)) if f.borrow().task) {
            return Err(ty("expected a Task"));
        }
        if done(task) {
            return Err(err("InvalidStateError", "step(): already done"));
        }
        let incoming = if n == "task_wakeup" {
            let dep = &args[1];
            self.async_op(
                "future_discard_from_awaited_by",
                &[dep.clone(), task.clone()],
                &Kw::new(),
            )?;
            self.call_method(dep, "result", &[]).map(|_| V::NONE)
        } else if let Some(exc) = args.get(1) {
            Err(exc.clone())
        } else {
            ok()
        };
        let previous = std::mem::replace(&mut self.scheduler.current, task.clone());
        let outer = std::mem::take(&mut self.handled);
        let outcome = self.step_task(task, incoming);
        self.handled = outer;
        self.scheduler.current = previous;
        outcome?;
        ok()
    }
    fn step_task(&mut self, task: &V, mut incoming: Py) -> Py<()> {
        let co = {
            let mut f = future(task).borrow_mut();
            f.waiting = V::NONE;
            if std::mem::take(&mut f.must_cancel)
                && !matches!(&incoming,Err(e) if e.is_err("CancelledError"))
            {
                incoming = Err(cancelled_exception(&f.message));
            }
            f.coro.clone()
        };
        let poll = match co.obj() {
            Some(Obj::Generator(_)) => self.resume(&co, incoming),
            Some(Obj::Await(_)) => self.poll_await(&co, incoming),
            _ => match incoming {
                Ok(v) => self.call_method(&co, "send", &[v]),
                Err(e) => self.call_method(&co, "throw", &[e]),
            },
        };
        match poll {
            Err(e) if e.is_err("StopIteration") => {
                let outcome = if future(task).borrow().must_cancel {
                    let mut s = future(task).borrow_mut();
                    s.must_cancel = false;
                    Err(cancelled_exception(&s.message))
                } else {
                    Ok(e.fault().unwrap().stop_value())
                };
                self.finish(task, outcome)
            }
            Err(e) if e.is_err("SystemExit") || e.is_err("KeyboardInterrupt") => {
                self.finish(task, Err(e.clone()))?;
                Err(e)
            }
            Err(e) => self.finish(task, Err(e)),
            Ok(v) if v.is_none() => self.enqueue_step(task, None, false),
            Ok(v) => self.suspend_task(task, &v),
        }
    }
    fn suspend_task(&mut self, task: &V, dep: &V) -> Py<()> {
        let blocking = self
            .get_optional(dep, "_asyncio_future_blocking")?
            .unwrap_or_default();
        let message = if !blocking.is_none() {
            let futures = self.import("asyncio.futures")?;
            let owner = self.call_method(&futures, "_get_loop", std::slice::from_ref(dep))?;
            if !owner.identical(&future(task).borrow().loop_ref) {
                format!(
                    "Task {} got Future {} attached to a different loop",
                    self.repr(task)?,
                    self.repr(dep)?
                )
            } else if !self.truth(&blocking)? {
                format!(
                    "yield was used instead of yield from in task {} with {}",
                    self.repr(task)?,
                    self.repr(dep)?
                )
            } else if dep.identical(task) {
                format!("Task cannot await on itself: {}", self.repr(task)?)
            } else {
                self.async_op(
                    "future_add_to_awaited_by",
                    &[dep.clone(), task.clone()],
                    &Kw::new(),
                )?;
                self.set_attr(dep, "_asyncio_future_blocking", &V::FALSE)?;
                let cb = V::bound(V::native("asyncio.task_wakeup"), task.clone());
                let add = self.get_attr(dep, "add_done_callback")?;
                let mut kw = Kw::new();
                kw.insert("context".into(), future(task).borrow().context_obj.clone());
                self.call(&add, &[cb], &kw)?;
                future(task).borrow_mut().waiting = dep.clone();
                if future(task).borrow().must_cancel {
                    let message = future(task).borrow().message.clone();
                    if self.cancel_waiter(dep, &message)? {
                        future(task).borrow_mut().must_cancel = false;
                    }
                }
                return Ok(());
            }
        } else if matches!(dep.obj(), Some(Obj::Generator(_))) {
            format!(
                "yield was used instead of yield from for generator in task {} with {}",
                self.repr(task)?,
                self.repr(dep)?
            )
        } else {
            format!("Task got bad yield: {}", self.repr(dep)?)
        };
        self.enqueue_step(task, Some(err("RuntimeError", message)), false)
    }
    fn cancel_waiter(&mut self, dep: &V, message: &V) -> Py<bool> {
        let cancel = self.get_attr(dep, "cancel")?;
        let mut kw = Kw::new();
        kw.insert("msg".into(), message.clone());
        let accepted = self.call(&cancel, &[], &kw)?;
        self.truth(&accepted)
    }
    pub(super) fn cancel_task(&mut self, task: &V, message: &V) -> Py<bool> {
        let mut f = future(task).borrow_mut();
        f.log_error = false;
        if f.outcome.is_some() {
            return Ok(false);
        }
        if f.task {
            f.cancellations += 1;
            let wait = f.waiting.clone();
            drop(f);
            if !wait.is_none() && self.cancel_waiter(&wait, message)? {
                return Ok(true);
            }
            let mut f = future(task).borrow_mut();
            f.must_cancel = true;
            f.message = message.clone();
        } else {
            f.message = message.clone();
            f.cancelled = true;
            drop(f);
            self.finish(task, Err(cancelled_exception(message)))?;
        }
        Ok(true)
    }
}
