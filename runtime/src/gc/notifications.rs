//! Finalization callbacks run at safe points. Warning hooks can raise
//! exceptions, resurrect an object or re-enter GC. Unraisable failures go to
//! sys.unraisablehook and never replace the active exception of the caller.
use super::*;

impl Vm {
    pub fn origin(&self) -> V {
        if self.origin_depth == 0 {
            return V::NONE;
        }
        V::tuple(
            self.stack
                .iter()
                .rev()
                .take(self.origin_depth)
                .map(|s| {
                    let code = &self.program.functions[s.code as usize];
                    let file = self.base.join(&code.file);
                    V::tuple(vec![
                        V::str(file.to_string_lossy()),
                        V::int(i64::from(code.positions[s.position as usize][0])),
                        V::str(&code.name),
                    ])
                })
                .collect(),
        )
    }
    pub fn unraisable(&mut self, message: &str, error: &V, object: &V) {
        if error.is_unsupported() {
            if self.unsupported.is_none() {
                self.unsupported = error.clone()
            }
            return;
        }
        let attrs = V::dict();
        attrs.put("exc_type", self.type_of(error).unwrap_or_default());
        attrs.put("exc_value", error.clone());
        attrs.put("exc_traceback", self.traceback(error));
        attrs.put("object", object.clone());
        attrs.put("err_msg", V::str(message));
        let arg = V::new(Obj::Record {
            kind: "UnraisableHookArgs".into(),
            attrs,
        });
        if let Some(hook) = self
            .modules
            .attr("sys")
            .and_then(|m| m.attrs()?.attr("unraisablehook"))
        {
            match self.call1(&hook, &arg) {
                Ok(_) => return,
                Err(e) if e.is_unsupported() => {
                    self.unsupported = e;
                    return;
                }
                Err(e) => {
                    eprintln!("Exception ignored in sys.unraisablehook:");
                    self.display_error(&e, &mut HashSet::new());
                }
            }
        }
        let _ = self.default_unraisable(&arg);
    }
    pub fn default_unraisable(&mut self, arg: &V) -> Py {
        let attrs = arg
            .attrs()
            .ok_or_else(|| ty("expected an unraisable exception"))?;
        let error = attrs
            .attr("exc_value")
            .ok_or_else(|| ty("expected an unraisable exception"))?;
        let message = attrs.attr("err_msg").unwrap_or_default();
        eprintln!("{}:", message.text().unwrap_or("Exception ignored"));
        self.display_error(&error, &mut HashSet::new());
        ok()
    }
    pub fn warn(&mut self, category: &str, message: &str, stacklevel: i64) -> Py {
        if let Some(warnings) = self.modules.attr("warnings")
            && let Some(hook) = warnings.attrs().and_then(|a| a.attr("warn"))
        {
            return self.call(
                &hook,
                &[
                    V::str(message),
                    self.classes[category].clone(),
                    V::int(stacklevel),
                ],
                &Kw::new(),
            );
        }
        if category != "DeprecationWarning" {
            eprintln!("{category}: {message}");
        }
        ok()
    }
    pub fn warn_unawaited(&mut self, co: &V) {
        let name = match co.obj() {
            Some(Obj::Generator(g)) => g.names.borrow()[1].clone(),
            _ => return,
        };
        let report = format!(
            "Exception ignored while finalizing coroutine {}",
            self.repr(co).unwrap_or_default()
        );
        if let Some(hook) = self
            .modules
            .attr("warnings")
            .and_then(|m| m.attrs()?.attr("_warn_unawaited_coroutine"))
        {
            match self.call1(&hook, co) {
                Ok(_) => return,
                Err(e) => {
                    self.unraisable(&report, &e, co);
                    if e.is_err("RuntimeWarning") || e.is_unsupported() {
                        return;
                    }
                }
            }
        }
        let msg = format!(
            "coroutine '{}' was never awaited",
            name.text().unwrap_or("<unknown>")
        );
        if let Err(e) = self.warn("RuntimeWarning", &msg, 1) {
            self.unraisable(&report, &e, co);
        }
    }
    pub(super) fn gc_event(&mut self, phase: &str, generation: i64, report: generations::Report) {
        let Some(cb) = self
            .modules
            .attr("gc")
            .and_then(|m| m.attrs()?.attr("callbacks"))
        else {
            return;
        };
        let Some(Obj::List(list)) = cb.obj() else {
            return;
        };
        let callbacks = list.borrow().clone();
        if callbacks.is_empty() {
            return;
        }
        let info = report.fields();
        info.put("generation", V::int(generation));
        let args = [V::str(phase), info];
        for hook in callbacks {
            if let Err(e) = self.call(&hook, &args, &Kw::new()) {
                self.unraisable(
                    "Exception ignored in garbage collection callback",
                    &e,
                    &hook,
                );
            }
        }
    }
}
