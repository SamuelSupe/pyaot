//! Dynamic attribute namespaces and read-only views of external mappings.
use super::*;
pub(crate) const PROXY_METHODS: &[&str] = &[
    "__contains__",
    "__getitem__",
    "__ior__",
    "__iter__",
    "__len__",
    "__or__",
    "__reversed__",
    "__ror__",
    "copy",
    "get",
    "items",
    "keys",
    "values",
];

impl V {
    pub fn namespace(&self) -> Option<&V> {
        if let Some(Obj::Record { kind, attrs }) = self.storage().obj()
            && kind == "SimpleNamespace"
        {
            Some(attrs)
        } else {
            None
        }
    }
    pub fn comparison_name(&self) -> String {
        if self.type_name() == "SimpleNamespace" {
            return "types.SimpleNamespace".into();
        }
        if let Some(Obj::Instance { class, .. }) = self.obj()
            && let Some(module) = class.borrow().attrs().and_then(|a| a.attr("__module__"))
            && module.text() == Some("collections")
        {
            return format!("collections.{}", self.type_name());
        }
        self.type_name().into_owned()
    }
}

impl Vm {
    pub fn init_namespaces(&self) {
        let simple = self.classes["SimpleNamespace"].attrs().unwrap();
        simple.put("__module__", V::str("types"));
        simple.put("__replace__", V::native("@__replace__"));
        let proxy = self.classes["mappingproxy"].attrs().unwrap();
        for name in PROXY_METHODS {
            proxy.put(name, V::native(format!("@{name}")))
        }
        proxy.put(
            "__class_getitem__",
            V::new(Obj::ClassMethod(V::native("@__class_getitem__"), V::dict())),
        );
        self.classes["FrameLocalsProxy"].attrs().unwrap().put(
            "__doc__",
            V::str("A live mapping onto the local variables of an optimized frame."),
        );
    }
    pub fn initialize_namespace(&mut self, dest: &V, args: &[V], kw: &Kw) -> Py {
        arity("SimpleNamespace", args, 0, 1)?;
        if let Some(input) = args.first() {
            let fields = V::dict();
            self.update(&fields, input, false)?;
            if fields
                .map()?
                .pairs
                .borrow()
                .values()
                .any(|(k, _)| k.text().is_none())
            {
                return Err(ty("keywords must be strings"));
            }
            self.update(dest, &fields, false)?;
        }
        for (k, v) in kw {
            kw.write(dest, k, v)
        }
        ok()
    }
    pub fn replace_namespace(&mut self, obj: &V, args: &[V], kw: &Kw) -> Py {
        arity("__replace__", args, 0, 0)?;
        let fields = obj
            .namespace()
            .ok_or_else(|| ty("expected a SimpleNamespace"))?;
        let cls = self.type_of(obj)?;
        let result = self.call0(&cls)?;
        let Some(target) = result.namespace() else {
            let name = self.get_attr(&cls, "__qualname__")?;
            let module = self.get_attr(&cls, "__module__")?;
            return Err(ty(format!(
                "expect types.SimpleNamespace type, but {}.{}() returned '{}' object",
                module.as_str()?,
                name.as_str()?,
                result.type_name()
            )));
        };
        self.update(target, fields, false)?;
        for (k, v) in kw {
            kw.write(target, k, v)
        }
        Ok(result)
    }
    pub fn namespace_repr(&mut self, obj: &V, fields: &V) -> Py<String> {
        let mut parts = Vec::new();
        for (key, value) in fields.map()?.snapshot() {
            if let Some(name) = key.text()
                && !name.is_empty()
            {
                parts.push(format!("{name}={}", self.repr(&value)?))
            }
        }
        let kind = if obj.is_user() {
            obj.type_name().into_owned()
        } else {
            "namespace".into()
        };
        Ok(format!("{kind}({})", parts.join(", ")))
    }
    pub fn proxy_entry(&mut self, view: &V, mapping: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        let count = usize::from(matches!(
            n,
            "__getitem__" | "__contains__" | "__or__" | "__ror__" | "__ior__" | "get"
        ));
        arity(n, args, count, count + usize::from(n == "get"))?;
        match n {
            "__getitem__" => self.get_item(mapping, &args[0]),
            "__len__" => Ok(V::int(self.length(mapping)? as i64)),
            "__iter__" => self.iter(mapping),
            "__contains__" => self.contains(mapping, &args[0]).map(V::bool),
            "__or__" => self.binary("|", view, &args[0]),
            "__ror__" => self.binary("|", &args[0], view),
            "__ior__" => self.inplace("|", view, &args[0]),
            "__reversed__" => self.construct("reversed", std::slice::from_ref(mapping), kw),
            _ => self.call_method(mapping, n, args),
        }
    }
    pub fn proxy_compare(&mut self, op: &str, a: &V, b: &V) -> Py {
        let equality = matches!(op, "==" | "!=");
        if !equality {
            let (method, reverse) = match op {
                "<" => ("__lt__", "__gt__"),
                "<=" => ("__le__", "__ge__"),
                ">" => ("__gt__", "__lt__"),
                _ => ("__ge__", "__le__"),
            };
            if let Some(out) = self.dispatch_pair(a, b, method, reverse, true)? {
                return Ok(out);
            }
            return Err(ty(format!(
                "'{op}' not supported between instances of '{}' and '{}'",
                a.comparison_name(),
                b.comparison_name()
            )));
        }
        let (mapping, other) = if let Some(Obj::Proxy(d)) = a.obj() {
            (d, b)
        } else if let Some(Obj::Proxy(d)) = b.obj() {
            if a.is_user() {
                let method = if op == "==" { "__eq__" } else { "__ne__" };
                if let Some(fun) = self.special(a, method)? {
                    let r = self.call1(&fun, b)?;
                    if !r.identical(&V::NOT_IMPL) {
                        return Ok(r);
                    }
                } else if op == "!="
                    && let Some(fun) = self.special(a, "__eq__")?
                {
                    let r = self.call1(&fun, b)?;
                    if !r.identical(&V::NOT_IMPL) {
                        return Ok(V::bool(!self.truth(&r)?));
                    }
                }
            }
            (d, a)
        } else {
            unreachable!()
        };
        // A reflected comparator can retain its argument. A mutable built-in
        // dictionary may be a class namespace, so send a copy to user code.
        if matches!(mapping.obj(), Some(Obj::Dict(_, false)))
            && !matches!(other.obj(), Some(Obj::Dict(..) | Obj::Proxy(_)))
        {
            return self.compare(op, &mapping.copy_namespace()?, other);
        }
        self.compare(op, mapping, other)
    }
}
