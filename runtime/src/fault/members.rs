//! Built-in exception fields are data descriptors, separate from user state.
use super::*;

impl Fault {
    pub fn members(&self) -> V {
        let mut fields = self.members.borrow_mut();
        if fields.is_none() {
            *fields = V::dict();
        }
        fields.clone()
    }

    pub fn member(&self, name: &str) -> Option<V> {
        let fields = self.members.borrow();
        if fields.is_none() {
            None
        } else {
            fields.attr(name)
        }
    }

    // Replacing .args later does not overwrite a separately initialized value.
    pub(super) fn init_payload(&self, x: &V) {
        if x.is_err("StopIteration") {
            let value = self.first();
            if !value.is_none() || !self.members.borrow().is_none() {
                self.members().put("value", value);
            }
        } else if x.is_err("SystemExit") {
            let code = if self.arguments().len() > 1 {
                self.args.borrow().clone()
            } else {
                self.first()
            };
            self.members().put("code", code);
        } else if x.is_err("ImportError") && self.arguments().len() == 1 {
            self.members().put("msg", self.first());
        }
    }

    pub fn stop_value(&self) -> V {
        self.member("value").unwrap_or_default()
    }
}

impl Vm {
    pub(crate) fn init_exception_members(&self) {
        for (kind, names) in [
            (
                "BaseException",
                "args __cause__ __context__ __suppress_context__ __traceback__",
            ),
            ("BaseExceptionGroup", "message exceptions"),
            ("StopIteration", "value"),
            ("SystemExit", "code"),
            (
                "OSError",
                "errno strerror filename filename2 characters_written",
            ),
            ("NameError", "name"),
            ("AttributeError", "name obj"),
            ("ImportError", "msg name path name_from"),
            (
                "SyntaxError",
                "msg filename lineno offset text end_lineno end_offset print_file_and_line _metadata",
            ),
            ("UnicodeEncodeError", "encoding object start end reason"),
            ("UnicodeDecodeError", "encoding object start end reason"),
            ("UnicodeTranslateError", "encoding object start end reason"),
        ] {
            let owner = &self.classes[kind];
            let attrs = owner.attrs().unwrap();
            for name in names.split_whitespace() {
                attrs.put(
                    name,
                    V::new(Obj::Member(owner.clone(), name.into(), usize::MAX)),
                );
            }
        }
    }

    pub(crate) fn get_exception_member(&mut self, x: &V, name: &str) -> Py {
        let f = x.fault().ok_or_else(|| ty("expected an exception"))?;
        Ok(match name {
            "args" => f.args.borrow().clone(),
            "__cause__" => f.cause.borrow().clone(),
            "__context__" => f.context.borrow().clone(),
            "__suppress_context__" => V::bool(f.suppress.get()),
            "__traceback__" => self.traceback(x),
            "message" | "exceptions" => {
                let (message, children) = f.group.as_ref().ok_or_else(|| attr_error(x, name))?;
                if name == "message" {
                    message.clone()
                } else {
                    children.clone()
                }
            }
            "characters_written" => f.member(name).ok_or_else(|| attr_error(x, name))?,
            "start" | "end" => f.member(name).unwrap_or_else(|| V::int(0)),
            _ => f.member(name).unwrap_or_default(),
        })
    }

    pub(crate) fn write_exception_member(&mut self, x: &V, key: &str, value: Option<&V>) -> Py {
        let f = x.fault().ok_or_else(|| ty("expected an exception"))?;
        if matches!(key, "message" | "exceptions") {
            return Err(attr_error(x, key));
        }
        let Some(value) = value else {
            if matches!(key, "args" | "__traceback__" | "__cause__" | "__context__") {
                return Err(ty(format!("{key} may not be deleted")));
            }
            if matches!(key, "__suppress_context__" | "start" | "end") {
                return Err(ty("can't delete numeric/char attribute"));
            }
            if key == "characters_written" && f.member(key).is_none() {
                return Err(attr_error(x, key));
            }
            f.members().remove(key);
            return ok();
        };
        if self.set_exception_attr(x, key, value)? {
            return ok();
        }
        match key {
            "start" | "end" => f.members().put(key, V::int(self.index(value)?)),
            "characters_written" => {
                let count = self
                    .index_integer(value)?
                    .to_i64()
                    .ok_or_else(|| value_error("cannot fit integer into an index-sized integer"))?;
                if count == -1 {
                    f.members().remove(key);
                } else {
                    f.members().put(key, V::int(count));
                }
            }
            _ => f.members().put(key, value.clone()),
        }
        ok()
    }

    pub(crate) fn reduce_exception(&self, x: &V, class: V, e: &Fault) -> Py {
        let mut args = e.args.borrow().clone();
        let mut state = e.fields();
        if x.is_err("OSError")
            && e.arguments().len() == 2
            && let Some(filename) = e.member("filename")
        {
            let mut items = e.arguments();
            items.push(filename);
            if let Some(other) = e.member("filename2") {
                items.extend([V::NONE, other]);
            }
            args = V::tuple(items);
        } else if x.is_err("AttributeError") || x.is_err("ImportError") {
            // AttributeError.obj can be an unpicklable object graph. The
            // failing attribute name and args are sufficient to reconstruct it.
            state = state.copy_namespace()?;
            if let Some(name) = e.member("name") {
                state.put("name", name);
            }
            if x.is_err("AttributeError") {
                state.put("args", args.clone());
            } else {
                for key in ["path", "name_from"] {
                    if let Some(value) = e.member(key) {
                        state.put(key, value);
                    }
                }
            }
        }
        let mut parts = vec![class, args];
        if e.dict_exposed.get() || state.map()?.len() != 0 {
            parts.push(state);
        }
        Ok(V::tuple(parts))
    }
}
