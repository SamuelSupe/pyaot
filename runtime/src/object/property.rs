//! Built-in properties keep the accessor triple and documentation origin
//! together. Subclasses keep their ordinary Python slots and descriptor hooks.
use super::*;

impl Vm {
    pub fn new_property(&mut self, args: &[V], kw: &Kw) -> Py {
        let value = V::new(Obj::Property(V::dict()));
        self.init_property(&value, args, kw)?;
        Ok(value)
    }

    pub fn init_property(&mut self, p: &V, args: &[V], kw: &Kw) -> Py {
        let Some(Obj::Property(fields)) = p.storage().obj() else {
            return Err(ty("expected property"));
        };
        let [get, set, del, doc] = named("property", args, kw, ["fget", "fset", "fdel", "doc"], 0)?;
        for (name, value) in [("fget", get), ("fset", set), ("fdel", del)] {
            fields.put(name, value.cloned().unwrap_or_default())
        }
        fields.remove("__name__");
        let mut doc = doc.cloned().unwrap_or_default();
        let infer = doc.is_none() && get.is_some_and(|v| !v.is_none());
        if infer {
            doc = self
                .get_optional(get.unwrap(), "__doc__")?
                .unwrap_or_default()
        }
        let from_getter = infer && !doc.is_none();
        fields.put("getter_doc", V::bool(from_getter));
        if p.is_user() {
            // A subclass may declare __doc__ as a slot, omit its dictionary,
            // or override __setattr__. Only inferred docs require a writable slot.
            if let Err(e) = self.set_attr(p, "__doc__", &doc)
                && (from_getter || !e.is_err("AttributeError"))
            {
                return Err(e);
            }
        } else {
            fields.put("__doc__", doc)
        }
        ok()
    }

    pub fn property_attribute(&mut self, p: &V, fields: &V, name: &str) -> Py {
        if let Some(value) = fields.attr(name) {
            return Ok(value);
        }
        if name == "__name__" {
            if let Some(get) = fields.attr("fget").filter(|v| !v.is_none())
                && let Some(value) = self.get_optional(&get, name)?
            {
                return Ok(value);
            }
            return Err(attr_error(p, name));
        }
        if name == "__isabstractmethod__" {
            for k in ["fget", "fset", "fdel"] {
                if let Some(accessor) = fields.attr(k).filter(|v| !v.is_none())
                    && let Some(v) = self.get_optional(&accessor, name)?
                    && self.truth(&v)?
                {
                    return Ok(V::TRUE);
                }
            }
            return Ok(V::FALSE);
        }
        ok()
    }

    pub fn property_call(&mut self, p: &V, op: &str, args: &[V], kw: &Kw) -> Py {
        let Some(Obj::Property(fields)) = p.storage().obj() else {
            return Err(ty("expected property"));
        };
        no_kw(op, kw)?;
        if op == "__set_name__" {
            if args.len() != 2 {
                return Err(ty(format!(
                    "__set_name__() takes 2 positional arguments but {} were given",
                    args.len()
                )));
            }
            fields.put("__name__", args[1].clone());
            return ok();
        }
        if matches!(op, "getter" | "setter" | "deleter") {
            arity(op, args, 1, 1)?;
            let next = |name: &str, field: &str| {
                if name == op && !args[0].is_none() {
                    args[0].clone()
                } else {
                    fields.attr(field).unwrap_or_default()
                }
            };
            let get = next("getter", "fget");
            let doc = if !get.is_none()
                && fields
                    .attr("getter_doc")
                    .is_some_and(|v| v.identical(&V::TRUE))
            {
                V::NONE
            } else {
                fields.attr("__doc__").unwrap_or_default()
            };
            let cls = self.type_of(p)?;
            let copy = self.call(
                &cls,
                &[get, next("setter", "fset"), next("deleter", "fdel"), doc],
                &Kw::new(),
            )?;
            if let Some(Obj::Property(dest)) = copy.storage().obj() {
                if let Some(name) = fields.attr("__name__") {
                    dest.put("__name__", name)
                } else {
                    dest.remove("__name__");
                }
            }
            return Ok(copy);
        }
        let (field, kind, count) = match op {
            "__get__" => ("fget", "getter", 1),
            "__set__" => ("fset", "setter", 2),
            "__delete__" => ("fdel", "deleter", 1),
            _ => return Err(attr_error(p, op)),
        };
        arity(op, args, count, if op == "__get__" { 2 } else { count })?;
        let obj = &args[0];
        if op == "__get__" && obj.is_none() {
            if args.get(1).is_none_or(V::is_none) {
                return Err(ty("__get__(None, None) is invalid"));
            }
            return Ok(p.clone());
        }
        let Some(accessor) = fields.attr(field).filter(|v| !v.is_none()) else {
            let class = self.type_of(obj)?;
            let owner = match class.obj() {
                Some(Obj::Class(c)) => c.qualname.borrow().as_str()?.to_owned(),
                _ => obj.type_name().to_string(),
            };
            let name = match self.property_attribute(p, fields, "__name__") {
                Ok(s) => format!(" {}", self.repr(&s)?),
                Err(e) if e.is_err("AttributeError") => String::new(),
                Err(e) => return Err(e),
            };
            return Err(err(
                "AttributeError",
                format!("property{name} of '{owner}' object has no {kind}"),
            ));
        };
        let value = self.call(&accessor, &args[..count], kw)?;
        if op == "__get__" { Ok(value) } else { ok() }
    }
}
