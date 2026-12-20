//! Virtual subclasses affect isinstance/issubclass but never alter physical
//! layout, descriptor lookup, or the method resolution order.
use super::*;

impl Vm {
    pub fn isinstance(&mut self, x: &V, cls: &V) -> Py<bool> {
        self.class_check(x, cls, false, 0)
    }
    pub fn issubclass(&mut self, child: &V, base: &V) -> Py<bool> {
        self.class_check(child, base, true, 0)
    }
    fn check_type_depth(&self, depth: usize) -> Py<()> {
        let level = self.stack.len() + depth;
        // A direct native type check does not push a Python frame. Each
        // nested tuple or class proxy traversal still spends one level.
        if level > self.recursion_limit || self.stack_exhausted() {
            return Err(err(
                "RecursionError",
                "maximum recursion depth exceeded in class check",
            ));
        }
        Ok(())
    }
    fn class_check(&mut self, x: &V, cls: &V, subclass: bool, depth: usize) -> Py<bool> {
        self.check_type_depth(depth)?;
        if !subclass && cls.class_name().is_some() && self.type_of(x)?.identical(cls) {
            return Ok(true);
        }
        if let Some(Obj::Record { kind, attrs }) = cls.obj()
            && kind == "UnionType"
        {
            let members = attrs
                .attr("__args__")
                .ok_or_else(|| ty("invalid union type"))?;
            return self.class_check(x, &members, subclass, depth + 1);
        }
        if let Some(Obj::Tuple(members)) = cls.storage().obj() {
            // Later entries can be invalid but must never be examined after a match.
            for member in members {
                if self.class_check(x, member, subclass, depth + 1)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        let check = if subclass {
            "__subclasscheck__"
        } else {
            "__instancecheck__"
        };
        if let Some(hook) = self.special(cls, check)? {
            let result = self.call1(&hook, x)?;
            return self.truth(&result);
        }
        if subclass {
            if x.class_name().is_some() && cls.class_name().is_some() {
                return self.subclass_protocol(x, cls);
            }
            return self.abstract_subclass(x, cls, depth);
        }
        if cls.class_name().is_some() {
            return self.default_isinstance(x, cls);
        }
        self.ensure_class(
            cls,
            "isinstance() arg 2 must be a type, a tuple of types, or a union",
        )?;
        let Some(apparent) = self.get_optional(x, "__class__")? else {
            return Ok(false);
        };
        self.walk_bases(&apparent, cls, depth)
    }
    pub fn abstract_subclass(&mut self, child: &V, base: &V, depth: usize) -> Py<bool> {
        self.ensure_class(child, "issubclass() arg 1 must be a class")?;
        self.ensure_class(
            base,
            "issubclass() arg 2 must be a class, a tuple of classes, or a union",
        )?;
        self.walk_bases(child, base, depth)
    }
    fn ensure_class(&mut self, value: &V, message: &str) -> Py<()> {
        if value.class_name().is_some()
            || self
                .get_optional(value, "__bases__")?
                .is_some_and(|v| matches!(v.storage().obj(), Some(Obj::Tuple(_))))
        {
            return Ok(());
        }
        Err(ty(message))
    }
    // Class proxies can synthesize a different tuple on every lookup. Keep the
    // returned tuple alive during traversal and propagate errors from properties.
    fn walk_bases(&mut self, child: &V, base: &V, depth: usize) -> Py<bool> {
        self.check_type_depth(depth)?;
        if child.identical(base) {
            return Ok(true);
        }
        if child.class_name().is_some() && base.class_name().is_some() {
            return Ok(self.subtype(child, base));
        }
        if let Some(bases) = self.get_optional(child, "__bases__")?
            && let Some(Obj::Tuple(items)) = bases.storage().obj()
        {
            for parent in items {
                if self.walk_bases(parent, base, depth + 1)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
    pub fn subclass_protocol(&mut self, child: &V, base: &V) -> Py<bool> {
        if let Some(Obj::Class(cls)) = base.obj()
            && self.class_lookup(&cls.meta.borrow(), "_abc_meta").is_some()
            && self.class_lookup(base, "__subclasshook__").is_some()
        {
            let hook = self.get_attr(base, "__subclasshook__")?;
            let result = self.call1(&hook, child)?;
            if !result.identical(&V::NOT_IMPL) {
                if !result.identical(&V::TRUE) && !result.identical(&V::FALSE) {
                    return Err(err(
                        "AssertionError",
                        "__subclasshook__ must return either False, True, or NotImplemented",
                    ));
                }
                return Ok(result.identical(&V::TRUE));
            }
        }
        if self.public_subtype(child, base) {
            return Ok(true);
        }
        if let Some(Obj::Class(cls)) = base.obj()
            && self.class_lookup(&cls.meta.borrow(), "_abc_meta").is_some()
            && self.class_lookup(base, "__subclasses__").is_some()
        {
            let children = self.call_method(base, "__subclasses__", &[])?;
            if !matches!(children.storage().obj(), Some(Obj::List(_))) {
                return Err(ty("__subclasses__() must return a list"));
            }
            for sub in self.collect_sequence(&children)? {
                if sub.class_name().is_none() {
                    return Err(ty("issubclass() arg 2 must be a class"));
                }
                if self.public_subtype(child, &sub) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
    pub fn public_subtype(&self, candidate: &V, base: &V) -> bool {
        if self.subtype(candidate, base) {
            return true;
        }
        if let Some(Obj::Class(c)) = base.obj()
            && c.attrs
                .attr("__module__")
                .is_some_and(|v| v.text() == Some("collections.abc"))
        {
            let kind = candidate
                .base_kind()
                .or_else(|| candidate.class_name().map(String::from))
                .unwrap_or_default();
            let has = |n| {
                self.class_lookup(candidate, n)
                    .is_some_and(|v| !v.is_none())
            };
            let sequence = matches!(
                kind.as_str(),
                "list" | "tuple" | "range" | "str" | "bytes" | "bytearray" | "memoryview"
            );
            let mapping = matches!(kind.as_str(), "dict" | "frozendict" | "mappingproxy");
            let set = matches!(kind.as_str(), "set" | "frozenset");
            let kind = if kind.starts_with("odict_") {
                kind[1..].to_owned()
            } else {
                kind
            };
            let view = matches!(kind.as_str(), "dict_keys" | "dict_items" | "dict_values");
            let builtin = match c.name.as_str() {
                "Mapping" => mapping,
                "MutableMapping" => kind == "dict",
                "Sequence" => sequence,
                "MutableSequence" => matches!(kind.as_str(), "list" | "bytearray"),
                "Set" => set || matches!(kind.as_str(), "dict_items" | "dict_keys"),
                "MutableSet" => kind == "set",
                "MappingView" => view,
                "KeysView" => kind == "dict_keys",
                "ItemsView" => kind == "dict_items",
                "ValuesView" => kind == "dict_values",
                "Iterable" => sequence || mapping || set || view || has("__iter__"),
                "Reversible" => {
                    sequence || mapping || view || has("__iter__") && has("__reversed__")
                }
                "Collection" => {
                    sequence
                        || mapping
                        || set
                        || view
                        || has("__iter__") && has("__len__") && has("__contains__")
                }
                "Iterator" => has("__iter__") && has("__next__"),
                "Callable" => {
                    has("__call__")
                        || matches!(
                            kind.as_str(),
                            "type"
                                | "function"
                                | "method"
                                | "builtin_function_or_method"
                                | "partial"
                        )
                }
                "Sized" => sequence || mapping || set || view || has("__len__"),
                "Container" => sequence || mapping || set || view || has("__contains__"),
                "Hashable" => {
                    !matches!(kind.as_str(), "dict" | "list" | "set" | "bytearray")
                        && self
                            .class_lookup(candidate, "__hash__")
                            .is_none_or(|v| !v.is_none())
                }
                _ => false,
            };
            if builtin {
                return true;
            }
        }
        if self.abc_registry.is_empty() {
            return false;
        }
        let mut seen = HashSet::new();
        let mut pending = vec![candidate.clone()];
        while let Some(next) = pending.pop() {
            if !seen.insert(next.id()) {
                continue;
            }
            for (parent, child) in &self.abc_registry {
                if let Some(sub) = child.upgrade().map(V::from_rc)
                    && self.subtype(&next, &sub)
                    && let Some(cls) = parent.upgrade().map(V::from_rc)
                {
                    if self.subtype(&cls, base) {
                        return true;
                    }
                    pending.push(cls);
                }
            }
        }
        false
    }

    pub fn abc_register(&mut self, base: &V, child: &V) -> Py {
        if child.class_name().is_none() {
            return Err(ty("Can only register classes"));
        }
        if self.public_subtype(child, base) {
            return Ok(child.clone());
        }
        if self.public_subtype(base, child) {
            return Err(err(
                "RuntimeError",
                "Refusing to create an inheritance cycle",
            ));
        }
        self.abc_registry
            .retain(|(a, b)| a.strong_count() > 0 && b.strong_count() > 0);
        self.abc_registry
            .push((base.downgrade(), child.downgrade()));
        self.abc_token += 1;
        Ok(child.clone())
    }
    pub fn native_descriptor(&self, symbol: String) -> V {
        self.descriptors_by_name
            .borrow_mut()
            .entry(symbol.clone())
            .or_insert_with(|| V::native(symbol))
            .clone()
    }
}
