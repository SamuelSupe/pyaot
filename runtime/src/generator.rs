use super::*;
impl Vm {
    pub fn resume(&mut self, obj: &V, incoming: Py) -> Py {
        let Some(Obj::Generator(g)) = obj.obj() else {
            return Err(ty("expected a generator"));
        };
        if g.running.get() {
            return Err(value_error(format!("{} already executing", g.name())));
        }
        if !g.started.get() && matches!(&incoming,Ok(v) if !v.is_none()) {
            return Err(ty(format!(
                "can't send non-None value to a just-started {}",
                if g.asynchronous {
                    "async generator"
                } else {
                    g.name()
                }
            )));
        }
        let Some(mut state) = g.state.take() else {
            return match incoming {
                _ if g.coroutine => Err(err(
                    "RuntimeError",
                    "cannot reuse already awaited coroutine",
                )),
                Err(e) => Err(e),
                _ if g.asynchronous => Err(Fault::make("StopAsyncIteration", V::NONE, vec![])),
                _ => Err(iter::stop(V::NONE)),
            };
        };
        if let Some(attrs) = state.frame.reflected.attrs() {
            attrs.put("_suspended", V::FALSE);
        }
        if !g.started.replace(true) && incoming.is_err() {
            return incoming;
        }
        // A thrown exception may carry another task's traceback. Chain it
        // against the suspended handler, not the caller that resumes us.
        if let Err(error) = &incoming
            && let Some(active) = state.frame.caught.last()
        {
            Self::chain_exception(error, active);
        }
        state.frame.incoming = incoming;
        g.running.set(true);
        let out = self.invoke_owned(&mut state, obj);
        g.running.set(false);
        if state.frame.pc != 0 {
            if let Some(attrs) = state.frame.reflected.attrs() {
                attrs.put("_suspended", V::TRUE);
            }
            g.state.replace(Some(state));
            return out;
        }
        if let Some(attrs) = state.frame.reflected.attrs() {
            attrs.remove("_generator");
        }
        match out {
            Ok(v) => {
                g.result.replace(v.clone());
                if g.asynchronous {
                    Err(Fault::make("StopAsyncIteration", V::NONE, vec![]))
                } else {
                    Err(iter::stop(v))
                }
            }
            Err(e)
                if e.is_err("StopIteration")
                    || g.asynchronous && e.is_err("StopAsyncIteration") =>
            {
                let stop = if e.is_err("StopIteration") {
                    "StopIteration"
                } else {
                    "StopAsyncIteration"
                };
                let error = err(
                    "RuntimeError",
                    format!(
                        "{} raised {stop}",
                        if g.asynchronous {
                            "async generator"
                        } else {
                            g.name()
                        }
                    ),
                );
                let fault = error.fault().unwrap();
                fault.cause.replace(e.clone());
                fault.context.replace(e);
                fault.suppress.set(true);
                Err(error)
            }
            Err(e) => Err(e),
        }
    }
    pub fn close_generator(&mut self, g: &V) -> Py {
        if matches!(g.obj(),Some(Obj::Generator(inner)) if !inner.running.get()&&inner.state.borrow().is_none())
        {
            return ok();
        }
        let error = Fault::make("GeneratorExit", V::NONE, vec![]);
        match self.resume(g, Err(error)) {
            Ok(_) => Err(err(
                "RuntimeError",
                format!("{} ignored GeneratorExit", g.type_name()),
            )),
            Err(e) if e.is_err("StopIteration") => Ok(e.fault().unwrap().stop_value()),
            Err(e) if e.is_err("GeneratorExit") || e.is_err("StopAsyncIteration") => ok(),
            Err(e) => Err(e),
        }
    }
    pub fn delegate(&mut self, frame: &mut Frame, it: &V) -> Py {
        let message = std::mem::replace(&mut frame.incoming, ok());
        frame.suspended_on = V::NONE;
        let result = match message {
            Err(e) if e.is_err("GeneratorExit") => {
                match self.get_optional(it, "close") {
                    Ok(Some(f)) => {
                        self.call0(&f)?;
                    }
                    Ok(None) => {}
                    Err(error) => self.unraisable(
                        "Exception ignored while looking up close attribute",
                        &error,
                        it,
                    ),
                }
                return Err(e);
            }
            incoming if matches!(it.obj(), Some(Obj::Await(_) | Obj::Future(_))) => {
                self.poll_await(it, incoming)
            }
            incoming if matches!(it.obj(), Some(Obj::Generator(_))) => self.resume(it, incoming),
            Err(e) => {
                if let Some(f) = self.get_optional(it, "throw")? {
                    self.call1(&f, &e)
                } else {
                    Err(e)
                }
            }
            Ok(s) if !s.is_none() => self.call_method(it, "send", &[s]),
            Ok(_) => self.next_raw(it),
        };
        if result.is_ok() {
            frame.suspended_on = it.clone();
        }
        match result {
            Err(e) if e.is_err("StopIteration") => {
                // A Python generator or coroutine returning through SEND
                // reports a synthetic StopIteration in the delegating frame.
                // Iterator exhaustion and native asynchronous yields do not.
                if matches!(it.obj(), Some(Obj::Generator(_))) {
                    self.monitor_event(tracing::monitoring::STOP, std::slice::from_ref(&e))?;
                }
                if self.tracing.lines() && matches!(it.obj(), Some(Obj::Generator(_))) {
                    self.trace_exception(&e)?;
                }
                frame.delegated = e.fault().unwrap().stop_value();
                Ok(V::END)
            }
            other => other,
        }
    }
    pub fn await_iter(&mut self, v: &V) -> Py {
        if matches!(v.obj(), Some(Obj::Await(_) | Obj::Future(_))) {
            return Ok(v.clone());
        }
        if let Some(Obj::Generator(g)) = v.obj()
            && (g.coroutine || g.iterable_coroutine)
        {
            if g.coroutine
                && g.state
                    .borrow()
                    .as_ref()
                    .is_some_and(|s| !s.frame.suspended_on.is_none())
            {
                return Err(err("RuntimeError", "coroutine is being awaited already"));
            }
            return Ok(v.clone());
        }
        if let Some(m) = self.special(v, "__await__")? {
            let cursor = self.call0(&m)?;
            if matches!(cursor.obj(),Some(Obj::Generator(g)) if g.coroutine||g.iterable_coroutine) {
                return Err(ty(format!(
                    "__await__() must return an iterator, not {}",
                    cursor.type_name()
                )));
            }
            if !self.is_iterator(&cursor)? {
                return Err(ty(format!(
                    "__await__() must return an iterator, not {}",
                    cursor.type_name()
                )));
            }
            return Ok(cursor);
        }
        Err(ty(format!("'{}' object can't be awaited", v.type_name())))
    }
}

impl Vm {
    pub fn generator_attribute(&mut self, owner: &V, g: &Generator, name: &str) -> Py<Option<V>> {
        if matches!(name, "__name__" | "__qualname__") {
            return Ok(Some(
                g.names.borrow()[usize::from(name == "__qualname__")].clone(),
            ));
        }
        let prefix = if g.coroutine {
            "cr_"
        } else if g.asynchronous {
            "ag_"
        } else {
            "gi_"
        };
        let Some(field) = name.strip_prefix(prefix) else {
            return Ok(None);
        };
        if field == "frame" && g.running.get() {
            return match self.stack.iter().rev().position(|f| f.id == g.frame_id) {
                Some(depth) => self.frame_snapshot(depth).map(Some),
                None => Ok(Some(V::NONE)),
            };
        }
        let mut state = g.state.borrow_mut();
        let live = state.as_mut();
        Ok(Some(match field {
            "code" => g.code.clone(),
            "state" => {
                let kind = if g.asynchronous {
                    "AGEN"
                } else if g.coroutine {
                    "CORO"
                } else {
                    "GEN"
                };
                let phase = if g.running.get() || g.asynchronous && g.awaiting.get() {
                    "RUNNING"
                } else if live.is_none() {
                    "CLOSED"
                } else if g.started.get() {
                    "SUSPENDED"
                } else {
                    "CREATED"
                };
                V::str(format!("{kind}_{phase}"))
            }
            "running" => V::bool(g.running.get() || g.asynchronous && g.awaiting.get()),
            "suspended" => {
                V::bool(g.started.get() && live.is_some() && !(g.asynchronous && g.awaiting.get()))
            }
            "yieldfrom" if prefix == "gi_" => {
                live.map_or(V::NONE, |s| s.frame.suspended_on.clone())
            }
            "await" if prefix != "gi_" => live.map_or(V::NONE, |s| s.frame.suspended_on.clone()),
            "origin" if prefix == "cr_" => g.origin.clone(),
            "frame" => {
                let Some(s) = live else {
                    return Ok(Some(V::NONE));
                };
                let record = &mut s.frame.reflected;
                if record.is_none() {
                    *record = V::new(Obj::Record {
                        kind: "frame".into(),
                        attrs: V::dict(),
                    });
                }
                let attrs = record.attrs().unwrap();
                attrs.put("_frame_id", V::big(g.frame_id.into()));
                attrs.put("_suspended", V::bool(g.started.get()));
                attrs.put("_generator", gc::weak::frame_owner(owner));
                attrs.put("f_trace", V::NONE);
                attrs.put("f_trace_lines", V::TRUE);
                attrs.put("f_trace_opcodes", V::FALSE);
                attrs.put("f_code", g.code.clone());
                attrs.put("f_locals", s.frame.env.locals_proxy());
                attrs.put("f_globals", s.frame.globals().clone());
                attrs.put("f_builtins", s.frame.env.as_env().builtins.clone());
                attrs.put(
                    "f_lineno",
                    V::int(
                        self.program.functions[s.frame.code as usize].positions
                            [s.frame.position as usize][0]
                            .into(),
                    ),
                );
                attrs.put("f_lasti", V::int(i64::from(s.frame.position) * 2));
                attrs.put("f_back", V::NONE);
                s.frame.reflected.clone()
            }
            _ => return Ok(None),
        }))
    }
}
