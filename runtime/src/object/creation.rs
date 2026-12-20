//! Class construction follows base resolution, metaclass selection, namespace
//! preparation, native class body, and finally the metaclass call.
use super::*;

impl Vm {
    pub fn wrap_method(&mut self, f: V, static_method: bool) -> Py {
        let attrs = V::dict();
        for key in ["__module__", "__name__", "__qualname__", "__doc__"] {
            if let Some(value) = self.get_optional(&f, key)? {
                attrs.put(key, value)
            }
        }
        Ok(V::new(if static_method {
            Obj::Static(f, attrs)
        } else {
            Obj::ClassMethod(f, attrs)
        }))
    }
    fn choose_meta(&self, mut meta: V, bases: &[V]) -> Py {
        if meta.class_name().is_none() {
            return Ok(meta);
        }
        for base in bases {
            let candidate = self.type_of(base)?;
            if self.subtype(&meta, &candidate) {
                continue;
            }
            if self.subtype(&candidate, &meta) {
                meta = candidate
            } else {
                return Err(ty(
                    "metaclass conflict: the metaclass of a derived class must be a subclass of the metaclasses of all its bases",
                ));
            }
        }
        Ok(meta)
    }
    pub fn build_class(&mut self, enclosing: &Frame, id: u32, bases: &V, kw: &V, types: &V) -> Py {
        let (name, qualname, doc) = {
            let c = &self.program.functions[id as usize];
            (c.name.clone(), c.qualname.clone(), c.doc.clone())
        };
        let mut original = bases.as_list()?.borrow().clone();
        if !types.is_none() {
            // PEP 695 appends a parameterized Generic before resolving MRO
            // entries. Metaclasses see it in __orig_bases__, even for Protocol.
            let typing = self.import("typing")?;
            let generic = self.get_attr(&typing, "Generic")?;
            let mut args = vec![];
            for (_, p) in types.map()?.snapshot() {
                if p.type_name() == "TypeVarTuple" {
                    let unpack = self.get_attr(&typing, "Unpack")?;
                    args.push(self.get_item(&unpack, &p)?);
                } else {
                    args.push(p)
                }
            }
            original.push(self.get_item(&generic, &V::tuple(args))?);
        }
        let original_tuple = V::tuple(original.clone());
        let mut resolved = Vec::new();
        let mut replaced = false;
        for base in original {
            if base.class_name().is_some() {
                resolved.push(base)
            } else if let Some(entries) = self.get_optional(&base, "__mro_entries__")? {
                let result = self.call1(&entries, &original_tuple)?;
                let Some(Obj::Tuple(items)) = result.obj() else {
                    return Err(ty("__mro_entries__ must return a tuple"));
                };
                resolved.extend_from_slice(items);
                replaced = true;
            } else if matches!(
                base.type_name().as_ref(),
                "TypeVar" | "TypeVarTuple" | "ParamSpec" | "ParamSpecArgs" | "ParamSpecKwargs"
            ) && matches!(base.obj(), Some(Obj::Record { .. }))
            {
                return Err(ty(format!(
                    "Cannot subclass an instance of {}",
                    base.type_name()
                )));
            } else if matches!(base.obj(),Some(Obj::Record{kind,..}) if kind=="UnionType") {
                return Err(ty(format!("Cannot subclass {}", self.repr(&base)?)));
            } else {
                resolved.push(base)
            }
        }
        let mut keywords = kw.kw()?;
        let meta = match keywords.shift_remove("metaclass") {
            Some(m) => m,
            None => {
                if let Some(base) = resolved.first() {
                    self.type_of(base)?
                } else {
                    self.classes["type"].clone()
                }
            }
        };
        let meta = self.choose_meta(meta, &resolved)?;
        let mut args = vec![V::str(&name), V::tuple(resolved)];
        let attrs = if let Some(prepare) = self.get_optional(&meta, "__prepare__")? {
            self.call(&prepare, &args, &keywords)?
        } else {
            V::dict()
        };
        if !attrs.storage().is_dict() && self.special(&attrs, "__getitem__")?.is_none() {
            let prefix = meta
                .class_name()
                .map(|m| format!("{m}."))
                .unwrap_or_else(|| "<metaclass>.".into());
            return Err(ty(format!(
                "{prefix}__prepare__() must return a mapping, not {}",
                attrs.type_name()
            )));
        }
        let code = &self.program.functions[id as usize];
        // A class header runs in the enclosing scope. Its body closes over
        // the lexical cells there, skipping any surrounding class namespace.
        let parent = self.type_scope(self.capture(&enclosing.env, &code.freevars, false), types);
        let first_line = code.line;
        let nonlocal_first = code.nonlocals.iter().any(|s| s == "__firstlineno__");
        let global_first = code.globals.iter().any(|s| s == "__firstlineno__");
        let body = code.class_body.clone().unwrap_or_default();
        let module = self
            .namespace_get(&attrs, "__name__")?
            .or_else(|| enclosing.globals().attr("__name__"))
            .unwrap_or_default();
        self.namespace_set(&attrs, "__module__", module)?;
        self.namespace_set(&attrs, "__qualname__", V::str(qualname))?;
        let first = V::int(first_line.into());
        if nonlocal_first {
            let cell = parent
                .as_env()
                .cell("__firstlineno__")
                .ok_or_else(|| err("NameError", "unbound __firstlineno__"))?;
            if let Some(Obj::Cell(slot)) = cell.obj() {
                slot.replace(first);
            }
        } else if global_first {
            enclosing.globals().put("__firstlineno__", first);
        } else {
            self.namespace_set(&attrs, "__firstlineno__", first)?;
        }
        if !types.is_none() {
            self.namespace_set(&attrs, "__type_params__", self.param_tuple(types))?;
        }
        if body.string_annotations && self.namespace_get(&attrs, "__annotations__")?.is_none() {
            self.namespace_set(&attrs, "__annotations__", V::dict())?;
        }
        if let Some(doc) = doc {
            self.namespace_set(&attrs, "__doc__", V::str(doc))?;
        }
        let cells = Env::local_cells(&self.program.functions[id as usize], &attrs);
        let classcell = cells.attr("__class__");
        let dictionary = cells.attr("__classdict__");
        let env = V::new(Obj::Env(Env {
            code: id,
            cells,
            vars: attrs.clone(),
            builtins: parent.as_env().builtins.clone(),
            parent,
            globals: enclosing.globals().clone(),
        }));
        let mut state = self.activation(id, env, V::NONE);
        self.invoke(&mut state)?;
        if !state.frame.class_annotations.is_none() {
            self.namespace_set(
                &attrs,
                "__annotate_func__",
                self.annotator(&state.frame.class_annotations),
            )?;
        }
        self.namespace_set(
            &attrs,
            "__static_attributes__",
            V::tuple(body.static_attributes.iter().map(V::str).collect()),
        )?;
        if let Some(cell) = dictionary {
            self.namespace_set(&attrs, "__classdictcell__", cell)?;
        }
        if let Some(cell) = &classcell {
            self.namespace_set(&attrs, "__classcell__", cell.clone())?;
        }
        if replaced {
            self.namespace_set(&attrs, "__orig_bases__", original_tuple)?;
        }
        args.push(attrs);
        let cls = self.call(&meta, &args, &keywords)?;
        if let Some(cell) = classcell
            && cls.class_name().is_some()
        {
            let value=cell.cell_value().ok_or_else(||err("RuntimeError",format!("__class__ not set defining '{name}'. Was __classcell__ propagated to type.__new__?")))?;
            if !value.identical(&cls) {
                return Err(ty("__class__ set to a different class"));
            }
        }
        Ok(cls)
    }
    pub fn make_class(&mut self, name: &str, bases: Vec<V>, attrs: V) -> Py {
        let meta = self.choose_meta(self.classes["type"].clone(), &bases)?;
        self.materialize_class(&meta, name, bases, V::NONE, attrs, &Kw::new())
    }
    pub fn type_new(&mut self, meta: &V, args: &[V], kw: &Kw) -> Py {
        if !self.subtype(meta, &self.classes["type"]) {
            return Err(ty("type.__new__ expects a metaclass"));
        }
        arity("type.__new__", args, 3, 3)?;
        let name = args[0].as_str()?;
        let Some(Obj::Tuple(items)) = args[1].storage().obj() else {
            return Err(ty("type() argument 2 must be tuple"));
        };
        if !matches!(args[2].storage().obj(), Some(Obj::Dict(..))) {
            return Err(ty("type() argument 3 must be dict"));
        }
        let mut bases = items.to_vec();
        if bases.is_empty() {
            bases.push(self.classes["object"].clone())
        }
        for base in &bases {
            if base.class_name().is_none() {
                if self.get_optional(base, "__mro_entries__")?.is_some() {
                    return Err(ty(
                        "type() doesn't support MRO entry resolution; use types.new_class()",
                    ));
                }
                return Err(ty("bases must be types"));
            }
            if [
                "TypeAliasType",
                "TypeVar",
                "TypeVarTuple",
                "ParamSpec",
                "ParamSpecArgs",
                "ParamSpecKwargs",
                "UnionType",
                "NoDefaultType",
                "_ConstEvaluator",
            ]
            .iter()
            .any(|n| self.classes.get(*n).is_some_and(|c| base.identical(c)))
            {
                return Err(ty(format!(
                    "type '{}' is not an acceptable base type",
                    self.type_label(base)?
                )));
            }
        }
        let winner = self.choose_meta(meta.clone(), &bases)?;
        if !winner.identical(meta) && self.class_lookup(&winner, "__new__").is_some() {
            return self.call(&winner, args, kw);
        }
        // Class dictionaries use exact strings for names. Copy subclass keys
        // without invoking their user equality during slot lookup.
        let attrs = V::dict();
        let mut non_string = false;
        for (key, k, v) in args[2].storage().map()?.known_entries() {
            if let Some(s) = k.text() {
                if k.is_user() {
                    attrs.put(s, v)
                } else {
                    attrs.map()?.put(key, k, v)
                }
            } else {
                non_string = true;
                attrs.map()?.put(key, k, v)
            }
        }
        if non_string {
            self.warn(
                "RuntimeWarning",
                &format!("non-string key in the namespace of class '{name}'"),
                1,
            )?;
        }
        let base_tuple = if !items.is_empty() && args[1].is_user() {
            args[1].clone()
        } else {
            V::NONE
        };
        self.materialize_class(&winner, name, bases, base_tuple, attrs, kw)
    }
    fn materialize_class(
        &mut self,
        meta: &V,
        name: &str,
        bases: Vec<V>,
        base_tuple: V,
        attrs: V,
        kw: &Kw,
    ) -> Py {
        if name.contains('\0') {
            return Err(value_error("type name must not contain null characters"));
        }
        if pytext::special(name) {
            codec::encode(name, "utf-8", "strict")?;
        }
        if let Some(doc) = attrs.attr("__doc__")
            && let Some(text) = doc.text()
            && pytext::special(text)
        {
            codec::encode(text, "utf-8", "strict")?;
        }
        if bases
            .iter()
            .any(|b| matches!(b.obj(),Some(Obj::Class(c)) if c.mro_epoch.get()==0))
        {
            return Err(ty("cannot extend an incomplete type"));
        }
        let mro = c3(&bases)?;
        if attrs.attr("__eq__").is_some() && attrs.attr("__hash__").is_none() {
            attrs.put("__hash__", V::NONE);
        }
        if attrs.attr("__module__").is_none() {
            let module = self
                .stack
                .last()
                .and_then(|s| s.env.as_env().globals.attr("__name__"))
                .unwrap_or_else(|| V::str("__main__"));
            attrs.put("__module__", module);
        }
        let qualname = attrs.remove("__qualname__").unwrap_or_else(|| V::str(name));
        if qualname.text().is_none() {
            return Err(ty("type __qualname__ must be a str"));
        }
        let class_cell = attrs.remove("__classcell__");
        let dict_cell = attrs.remove("__classdictcell__");
        if self.class_lookup(meta, "_abc_meta").is_some()
            && let Some(flags) = attrs.attr("__abc_tpflags__")
            && flags.as_i64()? & 96 == 96
        {
            return Err(ty("a class cannot be both a sequence and a mapping"));
        }
        for key in ["__new__", "__init_subclass__", "__class_getitem__"] {
            if let Some(f) = attrs.attr(key)
                && matches!(f.obj(), Some(Obj::Function(_)))
            {
                attrs.put(key, self.wrap_method(f, key == "__new__")?);
            }
        }
        let layout = self.class_layout(name, &bases, &attrs)?;
        if attrs.attr("__doc__").is_none() {
            attrs.put("__doc__", V::NONE)
        }
        self.validate_layout(&bases, layout.slots.len())?;
        let has_del = attrs.attr("__del__").is_some()
            || mro
                .iter()
                .any(|b| b.attrs().and_then(|a| a.attr("__del__")).is_some());
        let weak_refs = layout.weak
            && (attrs.attr("__slots__").is_some()
                || bases
                    .iter()
                    .any(|base| matches!(base.obj(),Some(Obj::Class(c)) if c.weak_refs))
                || !mro.iter().any(|b| {
                    b.identical(&self.classes["tuple"])
                        || b.identical(&self.classes["int"])
                        || b.identical(&self.classes["bytes"])
                }));
        let cls = V::new(Obj::Class(Box::new(Class {
            name: name.into(),
            py_name: RefCell::new(V::str(name)),
            qualname: RefCell::new(qualname),
            attrs: attrs.clone(),
            meta: RefCell::new(meta.clone()),
            has_finalizer: Cell::new(has_del),
            weak_refs,
            has_dict: layout.dict,
            slots: layout.offset + layout.slots.len(),
            slot_names: layout.slots.clone(),
            base_tuple: RefCell::new(base_tuple),
            bases: RefCell::new(bases),
            mro: RefCell::new(mro),
            mro_index: Cell::new(0),
            mro_epoch: Cell::new(0),
            mro_tuple: RefCell::default(),
            builtin: false,
            immutable: Cell::new(false),
        })));
        if attrs.map()?.custom.get() {
            self.mixed_classes.retain(|entry| entry.strong_count() != 0);
            self.mixed_classes.push(cls.downgrade());
        }
        for (i, key) in layout.slots.into_iter().enumerate() {
            attrs.put(
                &key,
                V::new(Obj::Member(cls.clone(), key.clone(), i + layout.offset)),
            );
        }
        // Share the generic descriptors across classes. They must not keep
        // an owner alive through an annotation closure's class namespace.
        for (field, enabled) in [("__weakref__", weak_refs), ("__dict__", layout.dict)] {
            if enabled && self.class_lookup(&cls, field).is_none() {
                let slot = self
                    .descriptors_by_name
                    .borrow_mut()
                    .entry(format!("getset:{field}"))
                    .or_insert_with(|| {
                        V::new(Obj::Member(
                            self.classes["object"].clone(),
                            field.into(),
                            usize::MAX,
                        ))
                    })
                    .clone();
                attrs.put(field, slot);
            }
        }
        if let Some(cell) = dict_cell {
            let Some(Obj::Cell(slot)) = cell.obj() else {
                return Err(ty("__classdictcell__ must be a nonlocal cell"));
            };
            slot.replace(attrs.clone());
        }
        if let Some(cell) = class_cell {
            let Some(Obj::Cell(slot)) = cell.obj() else {
                return Err(ty("__classcell__ must be a nonlocal cell"));
            };
            slot.replace(cls.clone());
        }
        self.metaclass_mro(&cls)?;
        if let Some(Obj::Class(c)) = cls.obj() {
            c.cache_order(&cls);
            c.mro_epoch.update(|n| n + 1);
        }
        let entries = attrs.map()?.snapshot();
        for (key, value) in entries {
            if (value.is_user() || matches!(value.obj(), Some(Obj::Property(..))))
                && let Some(set_name) = self.special(&value, "__set_name__")?
                && let Err(e) = self.call(&set_name, &[cls.clone(), key.clone()], &Kw::new())
            {
                let note = format!(
                    "Error calling __set_name__ on '{}' instance '{}' in '{}'",
                    value.type_name(),
                    key.as_str()?,
                    name
                );
                let _ = self.exception_method(&e, "add_note", &[V::str(note)], &Kw::new());
                return Err(e);
            }
        }
        let init = if let Some(Obj::Class(c)) = cls.obj() {
            c.mro
                .borrow()
                .iter()
                .find_map(|b| b.attrs()?.attr("__init_subclass__"))
        } else {
            None
        };
        if let Some(init) = init {
            let method = self.descriptor(init, &V::NONE, &cls)?;
            self.call(&method, &[], kw)?;
        } else if !kw.is_empty() {
            return Err(ty(format!(
                "{name}.__init_subclass__() takes no keyword arguments"
            )));
        }
        if self.class_lookup(meta, "_abc_meta").is_some() {
            self.refresh_abstract_methods(&cls)?
        }
        Ok(cls)
    }
    pub fn refresh_abstract_methods(&mut self, cls: &V) -> Py<()> {
        let Some(Obj::Class(c)) = cls.obj() else {
            return Err(ty("expected a class"));
        };
        let mut names = HashSet::new();
        for base in c.bases.borrow().iter() {
            if let Some(values) = base.attrs().and_then(|a| a.attr("__abstractmethods__"))
                && values.is_set()
            {
                for (k, _) in values.map()?.snapshot() {
                    names.insert(k.as_str()?.to_owned());
                }
            }
        }
        for (k, _) in c.attrs.map()?.snapshot() {
            if let Some(s) = k.text() {
                names.insert(s.to_owned());
            }
        }
        let methods = V::set(true);
        for name in names {
            let Some(v) = self.class_lookup(cls, &name) else {
                continue;
            };
            // The marker can be supplied by a descriptor property. Access it
            // outside the namespace iteration because it can run arbitrary code.
            let flag = self.get_optional(&v, "__isabstractmethod__")?;
            if let Some(value) = flag
                && self.truth(&value)?
            {
                let key = V::str(name);
                methods.map()?.put(self.key(&key)?, key, V::NONE);
            }
        }
        c.attrs.put("__abstractmethods__", methods);
        Ok(())
    }
}
