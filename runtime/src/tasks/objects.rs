//! Native Future and Task allocation. A subclass owns the public identity
//! used for callbacks even when the state lives in its private base value.
use super::*;

pub(crate) fn empty_future(task: bool) -> V {
    V::new(Obj::Future(Box::new(RefCell::new(Future {
        task,
        attrs: V::dict(),
        ..Default::default()
    }))))
}

impl Vm {
    pub(crate) fn initialize_future(&mut self, o: &V, args: &[V], kw: &Kw) -> Py {
        let state = future(o).borrow();
        if !state.loop_ref.is_none() {
            return Err(err("RuntimeError", "Future object is already initialized."));
        }
        let task = state.task;
        drop(state);
        if task {
            arity("Task", args, 1, 1)?;
            keywords("Task", kw, &["name", "context", "eager_start", "loop"])?;
        } else {
            arity("Future", args, 0, 0)?;
            keywords("Future", kw, &["loop"])?;
        }
        let event_loop = if let Some(l) = kw.get("loop").filter(|l| !l.is_none()) {
            l.clone()
        } else {
            self.resolve_loop()?
        };
        let source = self.future_source(&event_loop)?;
        if !future(o).borrow().loop_ref.is_none() {
            return Err(err("RuntimeError", "Future object is already initialized."));
        }
        future(o).borrow_mut().wrapped = o.payload().is_some();
        if task {
            self.schedule_new_task(o, &args[0], kw, source, event_loop)?;
        } else {
            let mut state = future(o).borrow_mut();
            state.loop_ref = event_loop;
            state.source = source;
        }
        ok()
    }

    fn future_source(&mut self, loop_ref: &V) -> Py {
        if self.modules.attr("asyncio.format_helpers").is_none() {
            return ok();
        }
        let enabled = self.call_method(loop_ref, "get_debug", &[])?;
        if !self.truth(&enabled)? {
            return ok();
        }
        let helpers = self.import("asyncio.format_helpers")?;
        let frame = self.visible_frame(0)?;
        self.call_method(&helpers, "extract_stack", &[frame])
    }

    pub(crate) fn future_repr(&mut self, o: &V) -> Py<String> {
        let (module, attr, kind) = if future(o).borrow().task {
            ("asyncio.base_tasks", "_task_repr", "Task")
        } else {
            ("asyncio.base_futures", "_future_repr", "Future")
        };
        if self.program.modules.iter().any(|m| m.name == module) {
            let helpers = self.import(module)?;
            return Ok(self
                .call_method(&helpers, attr, std::slice::from_ref(o))?
                .as_str()?
                .to_owned());
        }
        Ok(format!(
            "<{kind} {}>",
            if done(o) { "finished" } else { "pending" }
        ))
    }

    pub(crate) fn write_future_field(&mut self, o: &V, name: &str, value: &V) -> Py<bool> {
        match name {
            "_log_traceback" => {
                if self.truth(value)? {
                    return Err(value_error("_log_traceback can only be set to False"));
                }
                future(o).borrow_mut().log_error = false;
            }
            "_cancel_message" => future(o).borrow_mut().message = value.clone(),
            "_asyncio_future_blocking" => {
                let flag = self.truth(value)?;
                future(o).borrow_mut().blocking = flag;
            }
            "_log_destroy_pending" if future(o).borrow().task => {
                let flag = self.truth(value)?;
                future(o).borrow_mut().log_pending = flag;
            }
            "_state"
            | "_loop"
            | "_result"
            | "_exception"
            | "_source_traceback"
            | "_callbacks"
            | "_asyncio_awaited_by" => return Err(attr_error(o, name)),
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(crate) fn future_iterator(&self, o: &V) -> Py {
        if future(o).borrow().loop_ref.is_none() {
            return Err(err("RuntimeError", "Future object is not initialized."));
        }
        Ok(Await::FutureIter(o.clone(), false).object())
    }

    pub(super) fn schedule_done_callback(&mut self, o: &V, func: &V, context: V) -> Py<()> {
        let owner = future(o).borrow().loop_ref.clone();
        let callback = self.get_attr(&owner, "call_soon")?;
        let mut kw = Kw::new();
        kw.insert("context".into(), context);
        self.call(&callback, &[func.clone(), o.clone()], &kw)?;
        Ok(())
    }

    pub(crate) fn report_future(&mut self, o: &V) -> Py {
        let kind = o.type_name();
        let mut f = future(o).borrow_mut();
        let context = V::dict();
        if f.log_pending && f.outcome.is_none() {
            context.put("message", V::str("Task was destroyed but it is pending!"));
            context.put("task", o.clone());
        } else if f.log_error
            && let Some(Err(exc)) = &f.outcome
        {
            context.put(
                "message",
                V::str(format!("{kind} exception was never retrieved")),
            );
            context.put("exception", exc.clone());
            context.put("future", o.clone());
        } else {
            return ok();
        }
        f.log_error = false;
        f.log_pending = false;
        if !f.source.is_none() {
            context.put("source_traceback", f.source.clone());
        }
        let owner = f.loop_ref.clone();
        drop(f);
        self.call_method(&owner, "call_exception_handler", &[context])
    }

    fn schedule_new_task(&mut self, task: &V, co: &V, kw: &Kw, source: V, owner: V) -> Py {
        if !coroutine(co) {
            let module = self.import("asyncio.coroutines")?;
            let valid = self.call_method(&module, "iscoroutine", std::slice::from_ref(co))?;
            if !self.truth(&valid)? {
                return Err(ty(format!(
                    "a coroutine was expected, got {}",
                    self.repr(co)?
                )));
            }
        }
        let ctx = if let Some(ctx) = kw.get("context").filter(|value| !value.is_none()) {
            self.get_attr(ctx, "_data")
                .map_err(|_| ty("context must be a Context"))?
                .map()?;
            ctx.clone()
        } else {
            let contexts = self.import("contextvars")?;
            self.call_method(&contexts, "copy_context", &[])?
        };
        let eager = kw
            .get("eager_start")
            .map(|v| self.truth(v))
            .transpose()?
            .unwrap_or(false);
        self.scheduler.seq += 1;
        let name = if let Some(n) = kw.get("name").filter(|n| !n.is_none()) {
            self.string(n)?
        } else {
            format!("Task-{}", self.scheduler.seq)
        };
        {
            let mut state = future(task).borrow_mut();
            if !state.loop_ref.is_none() {
                return Err(err("RuntimeError", "Task object is already initialized."));
            }
            state.coro = co.clone();
            state.loop_ref = owner;
            state.source = source;
            state.name = name;
            state.log_pending = true;
            state.context_obj = ctx;
        }
        if self.scheduler.tasks.len() == self.scheduler.tasks.capacity() {
            self.scheduler.tasks.retain(|weak| weak.strong_count() != 0);
        }
        self.scheduler.tasks.push(task.downgrade());
        let running = self
            .scheduler
            .event_loop
            .identical(&future(task).borrow().loop_ref);
        self.enqueue_step(task, None, eager && running)?;
        ok()
    }
}
