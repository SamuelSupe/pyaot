//! Main-module failures are reported while modules and exit callbacks are
//! still live. Only the final GC pass sees sys.is_finalizing() set.
use super::*;

impl Vm {
    pub(super) fn system_exit(&mut self, error: &V) -> i32 {
        let code = self.get_attr(error, "code").unwrap_or_default();
        if code.is_none() {
            return 0;
        }
        if let Some(n) = code.integer() {
            return (&n & BigInt::from(255u32)).to_i32().unwrap_or(1);
        }
        let message = self.string(&code).unwrap_or_default();
        if let Ok(stream) = self.sys_stream("stderr", &self.stderr)
            && self
                .call_method(&stream, "write", &[V::str(format!("{message}\n"))])
                .is_ok()
        {
            return 1;
        }
        eprintln!("{message}");
        1
    }

    pub(super) fn uncaught_exception(&mut self, error: &V) -> i32 {
        let Some(attrs) = self.modules.attr("sys").and_then(|m| m.attrs()) else {
            self.display_error(error, &mut HashSet::new());
            return 1;
        };
        let kind = self.type_of(error).unwrap_or_default();
        let tb = self.traceback(error);
        attrs.put("last_exc", error.clone());
        attrs.put("last_type", kind.clone());
        attrs.put("last_value", error.clone());
        attrs.put("last_traceback", tb.clone());
        let hook = attrs.attr("excepthook");
        if !self.audit_hooks.is_empty() {
            let event = [
                hook.clone().unwrap_or_default(),
                kind.clone(),
                error.clone(),
                tb.clone(),
            ];
            if let Err(failure) = self.audit("sys.excepthook", &event) {
                if failure.is_err("RuntimeError") {
                    return 1;
                }
                self.unraisable("Exception ignored in audit hook", &failure, &V::NONE);
            }
        }
        if let Some(func) = hook {
            let args = [kind, error.clone(), tb];
            match self.call(&func, &args, &Kw::new()) {
                Ok(_) => return 1,
                Err(failure) if failure.is_err("SystemExit") => return self.system_exit(&failure),
                Err(failure) if failure.is_unsupported() => {
                    self.unsupported = failure;
                    return 78;
                }
                Err(failure) => {
                    eprintln!("Error in sys.excepthook:");
                    self.display_error(&failure, &mut HashSet::new());
                    eprintln!("\nOriginal exception was:");
                }
            }
        } else {
            eprintln!("sys.excepthook is missing");
        }
        self.display_error(error, &mut HashSet::new());
        1
    }

    pub fn atexit_call(&mut self, name: &str, args: &[V], kw: &Kw) -> Py {
        match name {
            "atexit.register" => {
                arity(name, args, 1, usize::MAX)?;
                if !self.is_callable(&args[0])? {
                    return Err(ty("the first argument must be callable"));
                }
                self.at_exit
                    .push(Rc::new((args[0].clone(), args[1..].to_vec(), kw.clone())));
                return Ok(args[0].clone());
            }
            "atexit.unregister" => {
                arity(name, args, 1, 1)?;
                no_kw(name, kw)?;
                // Equality can re-enter unregister or register. Remove the
                // exact registration compared, even if its position changed.
                for entry in self.at_exit.clone().into_iter().rev() {
                    if (args[0].identical(&entry.0) || self.equal(&args[0], &entry.0)?)
                        && let Some(i) = self.at_exit.iter().rposition(|e| Rc::ptr_eq(e, &entry))
                    {
                        self.at_exit.remove(i);
                    }
                }
            }
            _ => {
                arity(name, args, 0, 0)?;
                no_kw(name, kw)?;
                match name {
                    "atexit._clear" => self.at_exit.clear(),
                    "atexit._ncallbacks" => return Ok(V::int(self.at_exit.len() as i64)),
                    "atexit._run_exitfuncs" => self.run_exit_callbacks(),
                    _ => return Err(unsupported(name)),
                }
            }
        }
        ok()
    }

    pub(super) fn run_exit_callbacks(&mut self) {
        for entry in self.at_exit.clone().into_iter().rev() {
            let (func, args, kw) = entry.as_ref();
            if let Err(e) = self.call(func, args, kw) {
                let label = self.repr(func).unwrap_or_else(|_| "<callback>".into());
                self.unraisable(
                    &format!("Exception ignored in atexit callback {label}"),
                    &e,
                    &V::NONE,
                );
            }
        }
        self.at_exit.clear();
    }
}
