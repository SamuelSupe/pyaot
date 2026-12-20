//! Per-context trace hooks. A hook runs on the same native stack, with
//! recursive event delivery suspended. Trace frames are materialized lazily.
use super::*;
pub(crate) mod monitoring;

#[derive(Default)]
pub(crate) struct Hooks {
    monitor: monitoring::Monitoring,
    trace: V,
    profile: V,
    busy: bool,
}
impl Hooks {
    #[inline]
    pub fn lines(&self) -> bool {
        !self.busy && !self.trace.is_none()
    }
    #[inline]
    pub fn active(&self) -> bool {
        !self.busy && (!self.trace.is_none() || !self.profile.is_none() || self.monitor.active != 0)
    }
    #[inline]
    pub fn monitors(&self, events: u32) -> bool {
        !self.busy && self.monitor.active & events != 0
    }
    #[inline]
    pub fn profiling(&self) -> bool {
        !self.busy && !self.profile.is_none()
    }
}

impl Vm {
    pub fn trace_call(&mut self, name: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(name, kw)?;
        match name {
            "sys.gettrace" | "sys.getprofile" => {
                arity(name, args, 0, 0)?;
                Ok(if name == "sys.gettrace" {
                    self.tracing.trace.clone()
                } else {
                    self.tracing.profile.clone()
                })
            }
            "sys.settrace" | "sys.setprofile" => {
                arity(name, args, 1, 1)?;
                self.audit(name, &[])?;
                if name == "sys.settrace" {
                    self.tracing.trace = args[0].clone()
                } else {
                    self.tracing.profile = args[0].clone()
                }
                ok()
            }
            _ => {
                arity(name, args, 2, 2)?;
                let Some(Obj::Tuple(params)) = args[1].storage().obj() else {
                    return Err(ty("call_tracing() argument 2 must be tuple"));
                };
                let previous = std::mem::replace(&mut self.tracing.busy, false);
                let result = self.call(&args[0], params, &Kw::new());
                self.tracing.busy = previous;
                result
            }
        }
    }
    pub fn trace_line(&mut self, fr: &mut Frame) -> Py {
        let line = self.program.functions[fr.code as usize].positions[fr.position as usize][0];
        let previous = fr.last_line.replace((line, fr.position));
        if previous.is_none_or(|(last, site)| last != line || fr.position <= site) {
            self.monitor_event(monitoring::LINE, &[])?;
            self.trace_event("line", &V::NONE)?;
        }
        ok()
    }
    pub fn trace_opcode(&mut self) -> Py<()> {
        if self
            .stack
            .last()
            .and_then(|s| s.reflected.attrs())
            .and_then(|a| a.attr("f_trace_opcodes"))
            .is_some_and(|v| v.identical(&V::TRUE))
        {
            self.trace_event("opcode", &V::NONE)?;
        }
        Ok(())
    }
    pub fn trace_exception(&mut self, error: &V) -> Py<()> {
        let args = V::tuple(vec![
            self.type_of(error).unwrap_or_default(),
            error.clone(),
            self.traceback(error),
        ]);
        self.trace_event("exception", &args)
    }
    // Inlined comprehensions have private native activations but share
    // the lexical parent's Python frame and its expanded source table.
    fn trace_site(&self, mut position: u32) -> (usize, u32) {
        let mut index = self.stack.len() - 1;
        while index > 0 {
            let code = &self.program.functions[self.stack[index].code as usize];
            let Some(base) = code.inline_base else { break };
            let parent = &self.program.functions[self.stack[index - 1].code as usize];
            if (base + position) as usize >= parent.positions.len() {
                break;
            }
            position += base;
            index -= 1;
        }
        (index, position)
    }
    pub fn trace_event(&mut self, event: &str, arg: &V) -> Py<()> {
        if !self.tracing.active() || self.stack.is_empty() {
            return Ok(());
        }
        let (index, site) = self.trace_site(self.stack.last().unwrap().position);
        if index + 1 != self.stack.len() && matches!(event, "call" | "return" | "exception") {
            return Ok(());
        }
        let trace = if !self.tracing.lines() || event.starts_with("c_") {
            V::NONE
        } else if event == "call" {
            self.tracing.trace.clone()
        } else if let Some(attrs) = self.stack[index].reflected.attrs() {
            if event == "line"
                && attrs
                    .attr("f_trace_lines")
                    .is_some_and(|v| v.identical(&V::FALSE))
            {
                V::NONE
            } else {
                attrs.attr("f_trace").unwrap_or_default()
            }
        } else {
            V::NONE
        };
        let profile = if matches!(
            event,
            "call" | "return" | "c_call" | "c_exception" | "c_return"
        ) {
            self.tracing.profile.clone()
        } else {
            V::NONE
        };
        if trace.is_none() && profile.is_none() {
            return Ok(());
        }
        self.tracing.busy = true;
        let previous = std::mem::replace(&mut self.stack[index].position, site);
        let result = self.run_trace_hooks(&trace, &profile, event, arg);
        self.stack[index].position = previous;
        self.tracing.busy = false;
        result
    }
    fn run_trace_hooks(&mut self, trace: &V, profile: &V, event: &str, arg: &V) -> Py<()> {
        let frame = self.visible_frame(0)?;
        let args = [frame.clone(), V::str(event), arg.clone()];
        if !trace.is_none() {
            let attrs = frame.attrs().unwrap();
            match self.call(trace, &args, &Kw::new()) {
                Ok(next) => {
                    if !next.is_none() {
                        attrs.put("f_trace", next)
                    }
                }
                Err(e) => {
                    self.tracing.trace = V::NONE;
                    attrs.put("f_trace", V::NONE);
                    return Err(e);
                }
            }
        }
        if !profile.is_none()
            && let Err(e) = self.call(profile, &args, &Kw::new())
        {
            self.tracing.profile = V::NONE;
            return Err(e);
        }
        Ok(())
    }
}
