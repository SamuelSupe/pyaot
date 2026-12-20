//! Native task continuations and future state, driven by the linked
//! asyncio event loop. Callback invocation always releases the state borrow.
use super::*;
mod api;
mod objects;
mod step;
pub(crate) use objects::empty_future;

#[derive(Default)]
pub struct Scheduler {
    current: V,
    event_loop: V,
    tasks: Vec<std::rc::Weak<Obj>>,
    seq: u64,
}

#[derive(Default)]
pub struct Future {
    pub coro: V,
    pub task: bool,
    source: V,
    message: V,
    log_error: bool,
    log_pending: bool,
    wrapped: bool,
    blocking: bool,
    pub attrs: V,
    name: String,
    waiting: V,
    must_cancel: bool,
    cancellations: usize,
    outcome: Option<Py>,
    loop_ref: V,
    context_obj: V,
    awaited_by: Vec<std::rc::Weak<Obj>>,
    callbacks: Vec<(V, V)>,
    saved_trace: Vec<fault::Location>,
    cancelled: bool,
}
impl Future {
    pub(crate) fn needs_report(&self, wrapped: bool) -> bool {
        self.wrapped == wrapped && (self.log_error || (self.log_pending && self.outcome.is_none()))
    }
    pub fn visit(&self, mut f: impl FnMut(&V)) {
        f(&self.source);
        f(&self.message);
        f(&self.coro);
        f(&self.attrs);
        f(&self.waiting);
        if let Some(Ok(v) | Err(v)) = &self.outcome {
            f(v)
        }
        f(&self.loop_ref);
        f(&self.context_obj);
        for (func, ctx) in &self.callbacks {
            f(func);
            f(ctx);
        }
        for loc in &self.saved_trace {
            f(&loc.scope);
        }
    }
}
pub enum Await {
    FutureIter(V, bool),
    Next {
        generator: V,
        first: Option<Py>,
        op: &'static str,
        throw_args: Vec<V>,
    },
    Wrapper(V),
    Anext {
        awaitable: V,
        default: V,
        cursor: Option<V>,
    },
    Done(&'static str),
}
impl Await {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::FutureIter(..) => "FutureIter",
            Self::Next { op: "anext", .. } => "async_generator_asend",
            Self::Next { .. } => "async_generator_athrow",
            Self::Wrapper(_) => "coroutine_wrapper",
            Self::Anext { .. } => "anext_awaitable",
            Self::Done(kind) => kind,
        }
    }
    pub fn wrapper(co: &V) -> V {
        Self::Wrapper(co.clone()).object()
    }
    pub fn anext(awaitable: V, default: V) -> V {
        Self::Anext {
            awaitable,
            default,
            cursor: None,
        }
        .object()
    }
    pub fn visit(&self, mut f: impl FnMut(&V)) {
        match self {
            Self::Next {
                generator,
                first,
                throw_args,
                ..
            } => {
                for arg in throw_args {
                    f(arg)
                }
                f(generator);
                if let Some(Ok(v) | Err(v)) = first {
                    f(v)
                }
            }
            Self::Wrapper(co) | Self::FutureIter(co, _) => f(co),
            Self::Anext {
                awaitable,
                default,
                cursor,
            } => {
                f(awaitable);
                f(default);
                cursor.iter().for_each(f)
            }
            Self::Done(_) => {}
        }
    }
    fn object(self) -> V {
        V::new(Obj::Await(RefCell::new(self)))
    }
}
fn future(v: &V) -> &RefCell<Future> {
    let Some(Obj::Future(f)) = v.storage().obj() else {
        unreachable!("scheduler requires a future")
    };
    f
}
fn done(t: &V) -> bool {
    future(t).borrow().outcome.is_some()
}
fn result(t: &V) -> Py {
    let mut s = future(t).borrow_mut();
    s.log_error = false;
    if s.cancelled {
        if s.task
            && let Some(Err(e)) = s.outcome.replace(Ok(V::NONE))
        {
            return Err(e);
        }
        return Err(cancelled_exception(&s.message));
    }
    if let Some(Err(exc)) = &s.outcome
        && let Some(f) = exc.fault()
    {
        f.trace.replace(s.saved_trace.clone());
        f.traceback.replace(V::UNBOUND);
    }
    s.outcome
        .clone()
        .unwrap_or_else(|| Err(err("InvalidStateError", "Result is not set.")))
}
fn coroutine(v: &V) -> bool {
    matches!(v.obj(), Some(Obj::Await(_)))
        || matches!(v.obj(),Some(Obj::Generator(g)) if g.coroutine)
}
fn cancelled(t: &V) -> bool {
    future(t).borrow().cancelled
}
fn cancelled_exception(message: &V) -> V {
    Fault::make(
        "CancelledError",
        V::NONE,
        if message.is_none() {
            vec![]
        } else {
            vec![message.clone()]
        },
    )
}

impl Vm {
    fn running_loop(&self) -> Py {
        if self.scheduler.event_loop.is_none() {
            return Err(err("RuntimeError", "no running event loop"));
        }
        Ok(self.scheduler.event_loop.clone())
    }
    fn resolve_loop(&mut self) -> Py {
        if !self.scheduler.event_loop.is_none() {
            return self.running_loop();
        }
        let events = self.import("asyncio.events")?;
        self.call_method(&events, "_py_get_event_loop", &[])
    }
    pub fn finalize_generator(&mut self, g: &V) -> Py {
        if let Some(Obj::Generator(inner)) = g.obj() {
            if inner.coroutine && !inner.started.get() {
                self.warn_unawaited(g);
                return ok();
            }
            let callback = inner.async_finalizer.borrow().clone();
            if let Some(finish) = callback.filter(|f| !f.is_none()) {
                self.call1(&finish, g)?;
                return ok();
            }
        }
        self.close_generator(g)
    }
    fn finish(&mut self, task: &V, outcome: Py) -> Py<()> {
        let mut t = future(task).borrow_mut();
        t.waiting = V::NONE;
        if t.task {
            t.cancelled = matches!(&outcome,Err(e) if e.is_err("CancelledError"));
        }
        t.log_error = outcome.is_err() && !t.cancelled;
        if let Err(e) = &outcome
            && let Some(f) = e.fault()
        {
            t.saved_trace = f.trace.borrow().clone();
        }
        t.outcome = Some(outcome);
        let callbacks = std::mem::take(&mut t.callbacks);
        drop(t);
        // Looking up call_soon may run arbitrary code and mutate the callback list.
        for (func, context) in callbacks {
            self.schedule_done_callback(task, &func, context)?;
        }
        Ok(())
    }
    pub fn async_generator_op(&mut self, o: &V, n: &str, args: &[V]) -> Py {
        let message = match n {
            "__anext__" => {
                arity(n, args, 0, 0)?;
                ok()
            }
            "asend" => {
                arity(n, args, 1, 1)?;
                Ok(args[0].clone())
            }
            "athrow" if args.is_empty() => {
                return Err(ty("athrow expected at least 1 argument, got 0"));
            }
            "athrow" => {
                arity(n, args, 1, 3)?;
                if args.len() > 1 {
                    self.deprecated_throw(n)?;
                }
                ok()
            }
            "aclose" => {
                arity(n, args, 0, 0)?;
                Err(Fault::make("GeneratorExit", V::NONE, vec![]))
            }
            _ => return Err(attr_error(o, n)),
        };
        // The hooks belong to the loop that starts iteration, even if
        // the awaitable is driven or finalized under another loop.
        if let Some(Obj::Generator(g)) = o.obj()
            && g.async_finalizer.borrow().is_none()
        {
            let [first, finish] = self.asyncgen_hooks.clone();
            g.async_finalizer.replace(Some(finish));
            if !first.is_none() {
                self.call1(&first, o)?;
            }
        }
        let op = match n {
            "athrow" => "athrow",
            "aclose" => "aclose",
            _ => "anext",
        };
        Ok(Await::Next {
            generator: o.clone(),
            first: Some(message),
            op,
            throw_args: if n == "athrow" { args.to_vec() } else { vec![] },
        }
        .object())
    }
    pub fn close_await(&mut self, o: &V) -> Py {
        if let Some(Obj::Await(a)) = o.obj() {
            let kind = a.borrow().kind();
            match a.replace(Await::Done(kind)) {
                Await::Wrapper(co) => return self.close_generator(&co),
                Await::Anext {
                    awaitable, cursor, ..
                } => {
                    let target = cursor.unwrap_or(awaitable);
                    if let Some(f) = self.get_optional(&target, "close")? {
                        return self.call0(&f);
                    }
                }
                Await::Next {
                    generator,
                    first: None,
                    ..
                } => {
                    if let Some(Obj::Generator(g)) = generator.obj() {
                        g.awaiting.set(false)
                    }
                    match self.resume(
                        &generator,
                        Err(Fault::make("GeneratorExit", V::NONE, vec![])),
                    ) {
                        Ok(_) => {
                            return Err(err("RuntimeError", "coroutine ignored GeneratorExit"));
                        }
                        Err(e)
                            if !e.is_err("GeneratorExit")
                                && !e.is_err("StopAsyncIteration")
                                && !e.is_err("StopIteration") =>
                        {
                            return Err(e);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        ok()
    }
    pub fn poll_await(&mut self, o: &V, incoming: Py) -> Py {
        if matches!(o.storage().obj(), Some(Obj::Future(_))) {
            incoming?;
            if done(o) {
                return Err(iter::stop(result(o)?));
            }
            future(o).borrow_mut().blocking = true;
            return Ok(o.clone());
        }
        let Some(Obj::Await(cell)) = o.obj() else {
            return Err(ty("invalid awaitable"));
        };
        let kind = cell.borrow().kind();
        let mut state = cell.replace(Await::Done(kind));
        let outcome = match &mut state {
            Await::Next {
                generator,
                first,
                op,
                throw_args,
            } => {
                let close = *op == "aclose";
                let Some(Obj::Generator(g)) = generator.obj() else {
                    unreachable!()
                };
                if first.is_some() {
                    if g.awaiting.get() || g.running.get() {
                        return Err(err(
                            "RuntimeError",
                            format!("{op}(): asynchronous generator is already running"),
                        ));
                    }
                    if *op != "anext" && g.state.borrow().is_none() {
                        return Err(iter::stop(V::NONE));
                    }
                    if matches!(&incoming,Ok(v) if !v.is_none()) && *op != "anext" {
                        return Err(err(
                            "RuntimeError",
                            "can't send non-None value to a just-started coroutine",
                        ));
                    }
                }
                if *op == "athrow" && first.is_some() && matches!(&incoming,Ok(v) if v.is_none()) {
                    *first = Some(Err(self.normalize_throw(throw_args)?));
                }
                throw_args.clear();
                let initial = first.take();
                let msg = match incoming {
                    Ok(v) if v.is_none() => initial.unwrap_or(Ok(v)),
                    other => other,
                };
                g.awaiting.set(true);
                let result = match self.resume(generator, msg) {
                    Ok(v) => match v.obj() {
                        Some(Obj::Yielded(_)) if close => {
                            Err(err("RuntimeError", "async generator ignored GeneratorExit"))
                        }
                        Some(Obj::Yielded(x)) => Err(iter::stop(x.clone())),
                        _ => Ok(v),
                    },
                    Err(e) => {
                        if close && (e.is_err("GeneratorExit") || e.is_err("StopAsyncIteration")) {
                            Err(iter::stop(V::NONE))
                        } else {
                            Err(e)
                        }
                    }
                };
                if result.is_err() {
                    g.awaiting.set(false)
                }
                result
            }
            Await::FutureIter(target, started) => {
                incoming?;
                if done(target) {
                    return Err(iter::stop(result(target)?));
                }
                if *started {
                    return Err(err("RuntimeError", "await wasn't used with future"));
                }
                *started = true;
                future(target).borrow_mut().blocking = true;
                Ok(target.clone())
            }
            Await::Wrapper(co) => self.resume(co, incoming),
            Await::Anext {
                awaitable,
                default,
                cursor,
            } => {
                let it = match cursor {
                    Some(it) => it,
                    None => cursor.insert(self.await_iter(awaitable)?),
                };
                let out = match it.obj() {
                    Some(Obj::Await(_) | Obj::Future(_)) => self.poll_await(it, incoming),
                    Some(Obj::Generator(_)) => self.resume(it, incoming),
                    _ => match incoming {
                        Ok(v) if v.is_none() => self.next_raw(it),
                        Ok(v) => self.call_method(it, "send", &[v]),
                        Err(e) => self.call_method(it, "throw", &[e]),
                    },
                };
                match out {
                    Err(e) if e.is_err("StopAsyncIteration") => Err(iter::stop(default.clone())),
                    other => other,
                }
            }
            Await::Done("FutureIter") => {
                incoming?;
                Err(iter::stop(V::NONE))
            }
            Await::Done(kind) => Err(err(
                "RuntimeError",
                match *kind {
                    "async_generator_asend" => "cannot reuse already awaited __anext__()/asend()",
                    "async_generator_athrow" => "cannot reuse already awaited aclose()/athrow()",
                    _ => "cannot reuse already awaited coroutine",
                },
            )),
        };
        if outcome.is_ok() || matches!(state, Await::Wrapper(_) | Await::Anext { .. }) {
            cell.replace(state);
        }
        outcome
    }
}
