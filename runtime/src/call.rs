use super::*;
impl Vm {
    pub fn call0(&mut self, f: &V) -> Py {
        self.call(f, &[], &Kw::new())
    }
    pub fn call1(&mut self, f: &V, x: &V) -> Py {
        self.call(f, std::slice::from_ref(x), &Kw::new())
    }
    pub fn call_method(&mut self, obj: &V, n: &str, args: &[V]) -> Py {
        let method = self.get_attr(obj, n)?;
        self.call(&method, args, &Kw::new())
    }
    pub fn call(&mut self, f: &V, args: &[V], kw: &Kw) -> Py {
        self.call_site(f, args, kw, false)
    }
    pub fn call_site(&mut self, f: &V, args: &[V], kw: &Kw, expanded: bool) -> Py {
        if self.depth >= self.recursion_limit * 3 || self.stack_exhausted() {
            return Err(err(
                "RecursionError",
                "maximum recursion depth exceeded while calling a Python object",
            ));
        }
        // Direct dispatch unwraps Python methods around builtins before
        // profiling. A call with *args or **kwargs observes the method
        // object instead, which has no C call/return events of its own.
        let native = if self.tracing.profiling() {
            match f.obj() {
                Some(Obj::Native(_)) => Some(f),
                Some(Obj::Bound(inner, _)) => match inner.obj() {
                    Some(Obj::Native(n)) if n.starts_with('@') => Some(f),
                    Some(Obj::Native(_)) if !expanded => Some(inner),
                    _ => None,
                },
                _ => None,
            }
        } else {
            None
        };
        if let Some(target) = native {
            self.trace_event("c_call", target)?;
        }
        self.depth += 1;
        let value = self.call_inner(f, args, kw);
        self.depth -= 1;
        if let Some(target) = native
            && self.tracing.profiling()
        {
            self.trace_event(
                if value.is_ok() {
                    "c_return"
                } else {
                    "c_exception"
                },
                target,
            )?;
        }
        value
    }
    fn call_inner(&mut self, f: &V, args: &[V], kw: &Kw) -> Py {
        match f.obj() {
            Some(Obj::Function(fun)) => self.user_call(f, fun, args, kw),
            Some(Obj::Class(_)) => {
                if let Some(method) = self.special(f, "__call__")? {
                    return self.call(&method, args, kw);
                }
                self.call_class(f, args, kw)
            }
            Some(Obj::Bound(inner, owner)) => {
                if let Some(Obj::Native(n)) = inner.obj()
                    && let Some(name) = n.strip_prefix('@')
                {
                    return self.method(owner, name, args, kw);
                }
                let mut a = Vec::with_capacity(args.len() + 1);
                a.push(owner.clone());
                a.extend_from_slice(args);
                if matches!(inner.obj(), Some(Obj::Native(_))) {
                    self.call_inner(inner, &a, kw)
                } else {
                    self.call(inner, &a, kw)
                }
            }
            Some(Obj::WeakRef(r)) if r.proxy == Some(false) => {
                Err(ty("'weakref.ProxyType' object is not callable"))
            }
            Some(Obj::WeakRef(r)) if r.proxy == Some(true) => {
                self.call(&f.proxy_value()?.unwrap(), args, kw)
            }
            Some(Obj::WeakRef(r)) => {
                arity("weakref", args, 0, 0)?;
                no_kw("weakref", kw)?;
                Ok(r.upgrade().unwrap_or_default())
            }
            Some(Obj::Static(inner, _)) => self.call(inner, args, kw),
            Some(Obj::Partial(state)) => {
                let value::PartialData {
                    func: fun,
                    args: original,
                    keywords,
                    ..
                } = state.borrow().clone();
                let Some(Obj::Tuple(xs)) = original.obj() else {
                    unreachable!()
                };
                let minimum = xs.iter().filter(|x| x.identical(&self.placeholder)).count();
                if args.len() < minimum {
                    return Err(ty(format!(
                        "missing positional arguments in 'partial' call; expected at least {minimum}, got {}",
                        args.len()
                    )));
                }
                let mut a = Vec::with_capacity(xs.len() + args.len());
                let mut supplied = args.iter();
                for x in xs {
                    let value = if x.identical(&self.placeholder) {
                        supplied
                            .next()
                            .ok_or_else(|| ty("missing positional arguments for partial"))?
                    } else {
                        x
                    };
                    a.push(value.clone());
                }
                a.extend(supplied.cloned());
                let k = if kw.custom() || keywords.map()?.custom.get() {
                    // Snapshot the callable, arguments and mapping before any
                    // key invokes __hash__ or __eq__ and replaces partial state.
                    let merged = keywords.copy_namespace()?;
                    for (name, v) in kw {
                        let key = kw
                            .original(name)
                            .map_or_else(|| V::str(name), |(_, k)| k.clone());
                        self.put_item(&merged, &key, v)?;
                    }
                    merged.kw()?
                } else {
                    let mut merged = keywords.kw()?;
                    merged.extend(kw.clone());
                    merged
                };
                self.call(&fun, &a, &k)
            }
            Some(Obj::Native(n)) => {
                if let Some(name) = n.strip_prefix('@') {
                    let Some((obj, args)) = args.split_first() else {
                        return Err(ty("method requires an instance"));
                    };
                    self.method(obj, name, args, kw)
                } else if n.contains('.') {
                    self.standard(n, args, kw)
                } else {
                    self.builtin_call(n, args, kw)
                }
            }
            Some(Obj::Record { kind, attrs }) if kind == "KeyWrapper" => {
                let [obj] = named("KeyWrapper", args, kw, ["obj"], 1)?;
                let fields = attrs.copy_namespace()?;
                fields.put("obj", obj.unwrap().clone());
                Ok(V::new(Obj::Record {
                    kind: kind.clone(),
                    attrs: fields,
                }))
            }
            Some(Obj::Record { kind, attrs }) if kind == "GenericAlias" => {
                let origin = attrs
                    .attr("__origin__")
                    .ok_or_else(|| ty("missing generic origin"))?;
                let instance = self.call(&origin, args, kw)?;
                if let Some(ns) = instance.attrs() {
                    ns.put("__orig_class__", f.clone());
                }
                Ok(instance)
            }
            Some(Obj::Record { kind, attrs }) if kind == "_ConstEvaluator" => {
                no_kw("constevaluator.__call__", kw)?;
                arity("constevaluator.__call__", args, 1, 1)?;
                let value = attrs.attr("_value").unwrap_or_default();
                if self.index(&args[0])? == 4 {
                    if let Some(Obj::Tuple(items)) = value.obj() {
                        let parts = items
                            .iter()
                            .map(|v| self.type_label(v))
                            .collect::<Py<Vec<_>>>()?;
                        return Ok(V::str(format!("({})", parts.join(", "))));
                    }
                    return self.type_label(&value).map(V::str);
                }
                Ok(value)
            }
            Some(Obj::Record { kind, .. }) if kind == "NewType" => {
                arity("NewType", args, 1, 1)?;
                Ok(args[0].clone())
            }
            Some(Obj::Instance { .. }) if let Some(m) = self.special(f, "__call__")? => {
                self.call(&m, args, kw)
            }
            Some(Obj::Instance { .. })
                if matches!(f.storage().obj(), Some(Obj::Partial(_) | Obj::WeakRef(_)))
                    || f.is_user()
                        && matches!(f.storage().obj(),Some(Obj::Record{kind,..}) if kind=="GenericAlias") =>
            {
                self.call(f.storage(), args, kw)
            }
            _ => Err(ty(format!("'{}' object is not callable", f.type_name()))),
        }
    }
    pub fn call_class(&mut self, f: &V, args: &[V], kw: &Kw) -> Py {
        let Some(Obj::Class(class)) = f.obj() else {
            return Err(ty("expected a type"));
        };
        if self.subtype(f, &self.classes["BaseException"]) {
            let new = self.class_lookup(f, "__new__");
            let custom_new = new.is_some();
            let e = if let Some(new) = new {
                let fun = self.descriptor(new, &V::NONE, f)?;
                self.call(&V::bound(fun, f.clone()), args, kw)?
            } else {
                self.new_exception(f, args)?
            };
            if !self.subtype(&self.type_of(&e)?, f) {
                return Ok(e);
            }
            if let Some(init) = self.class_lookup(f, "__init__") {
                let result = self.call(&V::bound(init, e.clone()), args, kw)?;
                if !result.is_none() {
                    return Err(ty("__init__() should return None"));
                }
            } else if !(custom_new && self.subtype(f, &self.classes["OSError"])) {
                let allowed: &[&str] = if e.is_err("ImportError") {
                    &["name", "path", "name_from"]
                } else if e.is_err("NameError") {
                    &["name"]
                } else if e.is_err("AttributeError") {
                    &["name", "obj"]
                } else {
                    &[]
                };
                keywords(&class.name, kw, allowed)?;
                for (name, value) in kw {
                    e.fault().unwrap().members().put(name, value.clone());
                }
            }
            return Ok(e);
        }
        if class.builtin {
            return self.construct(&class.name, args, kw);
        }
        let meta = self.subtype(f, &self.classes["type"]);
        // A plain built-in __new__ descriptor does not change the native
        // allocation slot inherited from the storage base. A Python hook in
        // a parent, on the other hand, already installed dynamic dispatch.
        let new=self.class_lookup(f,"__new__").filter(|entry|{
            let native=|v:&V|matches!(v.obj(),Some(Obj::Native(n)) if n=="@__new__"||n.starts_with("@base:")&&n.ends_with(":__new__"));
            !native(entry)||class.mro.borrow().iter().any(|b|b.attrs().and_then(|ns|ns.attr("__new__")).is_some_and(|f|!native(&f)))
        });
        let obj = if let Some(new) = &new {
            let fun = self.descriptor(new.clone(), &V::NONE, f)?;
            self.call(&V::bound(fun, f.clone()), args, kw)?
        } else if meta {
            self.type_new(f, args, kw)?
        } else if let Some(kind) = f.base_kind() {
            self.construct_base(f, &kind, args, kw)?
        } else {
            self.allocate_instance(f)?
        };
        if !self.subtype(&self.type_of(&obj)?, f) {
            return Ok(obj);
        }
        if let Some(init) = self.special(&obj, "__init__")? {
            let v = self.call(&init, args, kw)?;
            if !v.is_none() {
                return Err(ty(format!(
                    "__init__() should return None, not '{}'",
                    v.type_name()
                )));
            }
        } else if let Some(data) = obj.payload() {
            if new.is_some() && matches!(data.obj(), Some(Obj::List(_))) {
                self.initialize_base(&obj, args, &Kw::new())?;
            } else {
                self.initialize_base(&obj, args, kw)?;
            }
        } else if !meta && (!args.is_empty() || !kw.is_empty()) && new.is_none() {
            return Err(ty(format!("{}() takes no arguments", class.name)));
        }
        Ok(obj)
    }
}
