//! The explicit and implicit forms of super() share the same binding checks.
//! Store the resolved class separately: a proxy can report a different
//! __class__, and changing the receiver afterwards must not redo the check.
use super::*;

impl Vm {
    pub fn init_super(&mut self, proxy: &V, args: &[V], kw: &Kw) -> Py {
        no_kw("super", kw)?;
        let Some(Obj::Super(state)) = proxy.storage().obj() else {
            return Err(ty("expected super"));
        };
        let (start, obj) = match args {
            [] => {
                let frame = self
                    .stack
                    .last()
                    .ok_or_else(|| err("RuntimeError", "super(): no current frame"))?;
                let Some(Obj::Function(f)) = frame.fun.obj() else {
                    return Err(err("RuntimeError", "super(): no arguments"));
                };
                let sig = &self.program.functions[f.code.get() as usize].signature;
                let arg = sig
                    .positional
                    .first()
                    .ok_or_else(|| err("RuntimeError", "super(): no arguments"))?;
                let this = frame
                    .env
                    .as_env()
                    .local(arg)
                    .ok_or_else(|| err("RuntimeError", "super(): arg[0] deleted"))?;
                let cell = f
                    .closure
                    .borrow()
                    .as_env()
                    .cell("__class__")
                    .ok_or_else(|| err("RuntimeError", "super(): __class__ cell not found"))?;
                let class = cell
                    .cell_value()
                    .ok_or_else(|| err("RuntimeError", "super(): empty __class__ cell"))?;
                if class.class_name().is_none() {
                    return Err(err(
                        "RuntimeError",
                        format!("super(): __class__ is not a type ({})", class.type_name()),
                    ));
                }
                (class, this)
            }
            [cls] => (cls.clone(), V::NONE),
            [cls, obj] => (cls.clone(), obj.clone()),
            _ => {
                return Err(ty(format!(
                    "super() expected at most 2 arguments, got {}",
                    args.len()
                )));
            }
        };
        let Some(name) = start.class_name() else {
            return Err(ty(format!(
                "super() argument 1 must be a type, not {}",
                start.type_name()
            )));
        };
        let owner = if obj.is_none() {
            V::NONE
        } else if obj.class_name().is_some() && self.subtype(&obj, &start) {
            obj.clone()
        } else {
            let cls = self.type_of(&obj)?;
            if self.subtype(&cls, &start) {
                cls
            } else if let Some(apparent) = self.get_optional(&obj, "__class__")?
                && apparent.class_name().is_some()
                && self.subtype(&apparent, &start)
            {
                apparent
            } else {
                let detail = if let Some(c) = obj.class_name() {
                    format!("type {c}")
                } else {
                    format!("instance of {}", obj.type_name())
                };
                return Err(ty(format!(
                    "super(type, obj): obj ({detail}) is not an instance or subtype of type ({name})."
                )));
            }
        };
        state.replace([start, obj, owner]);
        ok()
    }

    pub fn bind_super(&mut self, proxy: &V, obj: &V) -> Py {
        let Some(Obj::Super(state)) = proxy.storage().obj() else {
            return Err(ty("expected super"));
        };
        let [start, bound, _] = state.borrow().clone();
        if obj.is_none() || !bound.is_none() || start.is_none() {
            return Ok(proxy.clone());
        }
        self.call(&self.type_of(proxy)?, &[start, obj.clone()], &Kw::new())
    }

    pub fn super_get(&mut self, state: &RefCell<[V; 3]>, n: &str) -> Py<Option<V>> {
        let [start, obj, cls] = state.borrow().clone();
        match n {
            "__class__" => return Ok(None),
            "__thisclass__" => return Ok(Some(start)),
            "__self__" => return Ok(Some(obj)),
            "__self_class__" => return Ok(Some(cls)),
            _ => {}
        }
        let Some(Obj::Class(c)) = cls.obj() else {
            return Ok(None);
        };
        let class_bound = obj.identical(&cls);
        let bound = (!class_bound).then_some(&obj);
        let order = c.full_order(&cls);
        let Some(index) = order.iter().position(|base| base.identical(&start)) else {
            return Ok(None);
        };
        for base in &order[index + 1..] {
            if let Some(attr) = base.attrs().and_then(|a| a.attr(n)) {
                return self
                    .descriptor(attr, bound.unwrap_or(&V::NONE), &cls)
                    .map(Some);
            }
            if let Some(Obj::Class(parent)) = base.obj()
                && parent.builtin
            {
                if self.subtype(base, &self.classes["BaseException"])
                    && let Some(entry) = self.exception_entry(base, n, bound)
                {
                    return Ok(Some(entry));
                }
                if let Some(entry) = self.base_entry(&parent.name, n, bound) {
                    return Ok(Some(entry));
                }
            }
            if base.identical(&self.classes["type"])
                && let Some(value) = self.type_entry(n, &obj, !class_bound)
            {
                return Ok(Some(value));
            }
            if base.identical(&self.classes["object"]) && self.type_method("object", n) {
                if n == "__new__" || class_bound && n != "__init_subclass__" {
                    return Ok(Some(self.native_descriptor(format!("@{n}"))));
                }
                return Ok(Some(V::builtin_method(n, &obj)));
            }
        }
        Ok(None)
    }
}
