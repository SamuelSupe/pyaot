//! A subclass keeps its normal Python identity, attributes and slots. A private
//! value supplies the inherited built-in representation. Explicit base methods
//! operate directly on this value and cannot recurse through an override.
use super::*;

fn represented(kind: &str) -> bool {
    iter::TOOL_TYPES.contains(&kind)
        || matches!(
            kind,
            "Task"
                | "Future"
                | "super"
                | "property"
                | "module"
                | "int"
                | "float"
                | "complex"
                | "str"
                | "bytes"
                | "tuple"
                | "list"
                | "dict"
                | "set"
                | "bytearray"
                | "frozenset"
                | "frozendict"
                | "Random"
                | "ReferenceType"
                | "SimpleNamespace"
                | "GenericAlias"
                | "SimpleQueue"
                | "BytesIO"
                | "StringIO"
                | "partial"
                | "enumerate"
                | "map"
                | "filter"
                | "zip"
                | "reversed"
        )
}
pub(super) fn slot_owner(symbol: &str) -> Option<(&str, &str)> {
    match symbol {
        "@__type_new__" => Some(("type", "__new__")),
        "@__new__" => Some(("object", "__new__")),
        _ => symbol.strip_prefix("@base:")?.split_once(':'),
    }
}

fn mutable(kind: &str) -> bool {
    matches!(
        kind,
        "super"
            | "property"
            | "module"
            | "SimpleNamespace"
            | "list"
            | "dict"
            | "set"
            | "bytearray"
            | "Random"
            | "BytesIO"
            | "StringIO"
    )
}

impl V {
    // For these bases the inherited inequality slot compares native data.
    // Falling back to object.__ne__ would negate a user __eq__ or short-cut
    // identity, both incorrect for a numeric NaN or a container subclass.
    pub fn inherits_value_comparison(&self) -> bool {
        self.payload().is_some_and(|v| {
            matches!(
                v.type_name().as_ref(),
                "int"
                    | "float"
                    | "complex"
                    | "str"
                    | "bytes"
                    | "bytearray"
                    | "tuple"
                    | "list"
                    | "dict"
                    | "frozendict"
                    | "set"
                    | "frozenset"
                    | "SimpleNamespace"
                    | "ReferenceType"
                    | "GenericAlias"
            )
        })
    }

    pub fn payload(&self) -> Option<&V> {
        match self.obj() {
            Some(Obj::Instance { payload, .. }) if !payload.is_none() => Some(payload),
            _ => None,
        }
    }
    pub fn storage(&self) -> &V {
        self.payload().unwrap_or(self)
    }
    pub fn base_kind(&self) -> Option<String> {
        let Obj::Class(c) = self.obj()? else {
            return None;
        };
        if c.builtin && represented(&c.name) {
            return Some(c.name.clone());
        }
        c.mro.borrow().iter().find_map(|base| match base.obj() {
            Some(Obj::Class(k)) if k.builtin && represented(&k.name) => Some(k.name.clone()),
            _ => None,
        })
    }
}
impl Vm {
    pub(super) fn validate_layout(&self, bases: &[V], slots: usize) -> Py<()> {
        let mut kind = None;
        for base in bases {
            if let Some(Obj::Class(c)) = base.obj()
                && c.builtin
                && matches!(
                    c.name.as_str(),
                    "Template"
                        | "Interpolation"
                        | "TemplateIter"
                        | "Pattern"
                        | "Match"
                        | "SRE_Scanner"
                        | "sentinel"
                        | "bool"
                        | "range"
                        | "slice"
                        | "NoneType"
                        | "function"
                        | "builtin_function_or_method"
                        | "method_descriptor"
                        | "method-wrapper"
                        | "wrapper_descriptor"
                        | "method"
                        | "generator"
                        | "mappingproxy"
                        | "_PlaceholderType"
                        | "KeyWrapper"
                        | "_tee"
                        | "_grouper"
                        | "_tee_dataobject"
                )
            {
                let label = match c.name.as_str() {
                    "Match" | "Pattern" => format!("re.{}", c.name),
                    _ => c.name.clone(),
                };
                return Err(ty(format!("type '{label}' is not an acceptable base type")));
            }
            if let Some(native) = base.base_kind() {
                if slots > 0 && matches!(native.as_str(), "int" | "bytes") {
                    return Err(ty(
                        "nonempty __slots__ not supported for variable-length base type",
                    ));
                }
                if kind.as_ref().is_some_and(|old| *old != native) {
                    return Err(ty("multiple bases have instance lay-out conflict"));
                }
                kind = Some(native);
            }
        }
        Ok(())
    }
    pub fn construct_base(&mut self, cls: &V, kind: &str, args: &[V], kw: &Kw) -> Py {
        if kind == "int" && cls.identical(&self.classes["bool"]) {
            return Err(ty("int.__new__(bool) is not safe, use bool.__new__()"));
        }
        if !self
            .classes
            .get(kind)
            .is_some_and(|base| self.subtype(cls, base))
        {
            return Err(ty("invalid type for __new__"));
        }
        if kind == "ReferenceType" {
            let kw = if self.class_lookup(cls, "__init__").is_some() {
                &Kw::new()
            } else {
                kw
            };
            return self.reference_for_class(
                args,
                kw,
                false,
                (!cls.identical(&self.classes[kind])).then_some(cls),
            );
        }
        let value = if matches!(kind, "Task" | "Future") {
            tasks::empty_future(kind == "Task")
        } else if kind == "super" {
            V::new(Obj::Super(RefCell::default()))
        } else if kind == "module" {
            V::new(Obj::Module {
                name: String::new(),
                attrs: V::dict(),
                class: RefCell::default(),
            })
        } else if mutable(kind) {
            self.construct(kind, &[], &Kw::new())?
        } else if matches!(
            kind,
            "tuple"
                | "frozenset"
                | "float"
                | "filter"
                | "cycle"
                | "dropwhile"
                | "takewhile"
                | "filterfalse"
                | "islice"
                | "pairwise"
                | "starmap"
                | "chain"
        ) && !kw.is_empty()
            && self.class_lookup(cls, "__init__").is_some()
        {
            self.construct(kind, args, &Kw::new())?
        } else {
            self.construct(kind, args, kw)?
        };
        if cls.identical(&self.classes[kind]) {
            return Ok(value);
        }
        let value = if kind == "str" && value.is_user() {
            V::str(value.as_str()?)
        } else {
            value
        };
        let result = self.allocate_with_payload(cls, value)?;
        if let Some(Obj::Module { attrs: fields, .. }) = result.storage().obj()
            && let Some(Obj::Instance { attrs, .. }) = result.obj()
        {
            attrs.replace(fields.clone());
        }
        if let Some(fields) = result.namespace()
            && let Some(Obj::Instance { attrs, .. }) = result.obj()
        {
            attrs.replace(fields.clone());
        }
        if let Some(Obj::Partial(state)) = result.storage().obj()
            && let Some(Obj::Instance { attrs, .. }) = result.obj()
        {
            attrs.replace(state.borrow().attrs.clone());
        }
        Ok(result)
    }
    pub fn initialize_base(&mut self, obj: &V, args: &[V], kw: &Kw) -> Py {
        let storage = obj.storage();
        if matches!(storage.obj(), Some(Obj::Future(_))) {
            return self.initialize_future(obj, args, kw);
        }
        let kind = storage.type_name();
        let kind = kind.as_ref();
        if kind == "ReferenceType" {
            arity("ref", args, 1, 2)?;
            no_kw("ref", kw)?;
        }
        if kind == "property" {
            return self.init_property(obj, args, kw);
        }
        if kind == "super" {
            return self.init_super(obj, args, kw);
        }
        if kind == "module" {
            let [name, doc] = named("module", args, kw, ["name", "doc"], 1)?;
            let attrs = obj.attrs().ok_or_else(|| ty("expected a module"))?;
            attrs.put("__name__", V::str(name.unwrap().as_str()?));
            attrs.put("__doc__", doc.cloned().unwrap_or_default());
            for key in ["__loader__", "__package__", "__spec__"] {
                attrs.put(key, V::NONE)
            }
            return ok();
        }
        if !mutable(kind) {
            return ok();
        }
        if matches!(kind, "BytesIO" | "StringIO") {
            return self.memory_init(obj, args, kw);
        }
        if let Some(fields) = storage.namespace() {
            return self.initialize_namespace(fields, args, kw);
        }
        if kind == "Random" {
            return self.random_method(storage, "seed", args, kw);
        }
        if kind == "dict" {
            arity("dict.__init__", args, 0, 1)?;
            if let Some(items) = args.first() {
                self.update(storage, items, false)?;
            }
            for (key, value) in kw {
                storage.put(key, value.clone())
            }
            return ok();
        }
        if let Some(Obj::ByteArray(receiver)) = storage.obj() {
            return self.reinit_bytearray(receiver, args, kw);
        }
        let data = self.construct(kind, args, kw)?;
        match (storage.obj(), data.obj()) {
            (Some(Obj::List(a)), Some(Obj::List(b))) => {
                a.replace(b.take());
            }
            (Some(Obj::Set(a, false)), Some(Obj::Set(b, false))) => a.replace_from(b),
            _ => return Err(ty("unexpected object for native initializer")),
        }
        ok()
    }
    pub fn inherited_item(&mut self, obj: &V, key: &V) -> Py {
        let data = obj.storage();
        if data.is_dict() {
            if let Some(v) = self.lookup(data, key)? {
                return Ok(v);
            }
            if obj.is_user()
                && let Some(missing) = self.special(obj, "__missing__")?
            {
                return self.call1(&missing, key);
            }
            return Err(self.key_error(key));
        }
        self.get_item(data, key)
    }
    // Native slots are stored separately from Python attributes, so inherited
    // calls can use the original receiver. Expose those slots to reflection
    // (notably Enum's mixin discovery and structural ABCs) without modifying
    // dispatch tables or running a metaclass's __getattribute__.
    pub fn reflected_attrs(&self, cls: &V) -> V {
        let Some(Obj::Class(c)) = cls.obj() else {
            return cls.attrs().unwrap_or_else(V::dict);
        };
        if !c.builtin {
            return c.attrs.clone();
        }
        let attrs = V::dict();
        if let Some(Obj::Dict(map, _)) = c.attrs.obj() {
            for (k, v) in map.snapshot() {
                if let Some(n) = k.text() {
                    attrs.put(n, v)
                }
            }
        }
        let kind = c.name.as_str();
        if kind == "bool" {
            for key in [
                "__new__",
                "__repr__",
                "__invert__",
                "__and__",
                "__rand__",
                "__xor__",
                "__rxor__",
                "__or__",
                "__ror__",
            ] {
                attrs.put(key, self.native_descriptor(format!("@base:bool:{key}")));
            }
            return attrs;
        }
        if kind == "type" {
            for name in [
                "__or__",
                "__ror__",
                "__subclasscheck__",
                "__instancecheck__",
                "mro",
                "__subclasses__",
            ] {
                attrs.put(name, self.native_descriptor(format!("@{name}")));
            }
            for name in [
                "__name__",
                "__qualname__",
                "__module__",
                "__bases__",
                "__base__",
                "__mro__",
                "__dict__",
                "__doc__",
                "__annotations__",
                "__annotate__",
                "__type_params__",
                "__flags__",
                "__itemsize__",
                "__basicsize__",
            ] {
                attrs.put(
                    name,
                    V::new(Obj::Member(cls.clone(), name.into(), usize::MAX)),
                );
            }
        }
        if kind == "object" {
            attrs.put(
                "__class__",
                V::new(Obj::Member(cls.clone(), "__class__".into(), usize::MAX)),
            );
            for name in ["__init_subclass__", "__subclasshook__"] {
                attrs.put(
                    name,
                    V::new(Obj::ClassMethod(
                        self.native_descriptor(format!("@{name}")),
                        V::dict(),
                    )),
                );
            }
        }
        for n in [
            "__new__",
            "__init__",
            "__repr__",
            "__str__",
            "__format__",
            "__hash__",
            "__eq__",
            "__ne__",
            "__lt__",
            "__gt__",
            "__le__",
            "__ge__",
            "__iter__",
            "__next__",
            "__await__",
            "__aiter__",
            "__anext__",
            "__reversed__",
            "__contains__",
            "__len__",
            "__getitem__",
            "__setitem__",
            "__delitem__",
            "__call__",
            "__get__",
            "__set__",
            "__delete__",
            "__set_name__",
            "__index__",
            "__int__",
            "__float__",
            "__complex__",
            "__abs__",
            "__neg__",
            "__pos__",
            "__invert__",
            "__lshift__",
            "__rlshift__",
            "__rshift__",
            "__rrshift__",
            "__bytes__",
            "__round__",
            "__floor__",
            "__ceil__",
            "__trunc__",
            "__and__",
            "__or__",
            "__xor__",
            "__invert__",
            "__add__",
            "__sub__",
            "__mul__",
            "__mod__",
            "__truediv__",
            "__floordiv__",
            "__pow__",
            "__radd__",
            "__rsub__",
            "__rmul__",
            "__rmod__",
            "__rtruediv__",
            "__rfloordiv__",
            "__rpow__",
            "__iadd__",
            "__imul__",
            "__ror__",
            "__ior__",
            "__buffer__",
            "__release_buffer__",
            "__alloc__",
            "__dir__",
            "__enter__",
            "__exit__",
            "__class_getitem__",
            "__getnewargs__",
            "__getstate__",
            "__reduce__",
            "__reduce_ex__",
            "aclose",
            "add",
            "add_done_callback",
            "append",
            "as_integer_ratio",
            "asend",
            "athrow",
            "bit_count",
            "bit_length",
            "cancel",
            "cancelled",
            "cancelling",
            "capitalize",
            "casefold",
            "cast",
            "center",
            "clear",
            "close",
            "conjugate",
            "copy",
            "count",
            "decode",
            "deleter",
            "difference",
            "difference_update",
            "digest",
            "discard",
            "done",
            "empty",
            "encode",
            "end",
            "endswith",
            "exception",
            "expand",
            "expandtabs",
            "extend",
            "fileno",
            "filter",
            "find",
            "findall",
            "finditer",
            "flush",
            "format",
            "format_map",
            "fromkeys",
            "fullmatch",
            "get",
            "get_context",
            "get_coro",
            "get_loop",
            "get_name",
            "get_nowait",
            "get_stack",
            "getbuffer",
            "getter",
            "getvalue",
            "group",
            "groupdict",
            "groups",
            "has_default",
            "__typing_subst__",
            "__typing_prepare_subst__",
            "hex",
            "hexdigest",
            "index",
            "indices",
            "insert",
            "intersection",
            "intersection_update",
            "is_integer",
            "isalnum",
            "isalpha",
            "isascii",
            "isatty",
            "isdecimal",
            "isdigit",
            "isdisjoint",
            "isidentifier",
            "islower",
            "isnumeric",
            "isprintable",
            "isspace",
            "issubset",
            "issuperset",
            "istitle",
            "isupper",
            "items",
            "join",
            "keys",
            "ljust",
            "lower",
            "lstrip",
            "match",
            "partition",
            "pop",
            "popitem",
            "print_stack",
            "put",
            "put_nowait",
            "qsize",
            "read",
            "readable",
            "readinto",
            "readline",
            "readlines",
            "release",
            "remove",
            "remove_done_callback",
            "removeprefix",
            "removesuffix",
            "replace",
            "resize",
            "result",
            "reverse",
            "rfind",
            "rindex",
            "rjust",
            "rpartition",
            "rsplit",
            "rstrip",
            "search",
            "seek",
            "seekable",
            "send",
            "set_exception",
            "set_name",
            "set_result",
            "setdefault",
            "setter",
            "sort",
            "span",
            "split",
            "splitlines",
            "start",
            "startswith",
            "strip",
            "sub",
            "subn",
            "swapcase",
            "symmetric_difference",
            "symmetric_difference_update",
            "take_bytes",
            "tell",
            "throw",
            "title",
            "to_bytes",
            "tobytes",
            "tolist",
            "toreadonly",
            "translate",
            "truncate",
            "uncancel",
            "union",
            "update",
            "upper",
            "values",
            "writable",
            "write",
            "writelines",
            "zfill",
        ] {
            if attrs.attr(n).is_some() {
                continue;
            }
            let slot = if n == "__new__"
                && matches!(
                    kind,
                    "bool" | "NoneType" | "NotImplementedType" | "ellipsis"
                ) {
                Some(self.native_descriptor(format!("@base:{kind}:{n}")))
            } else if let Some(slot) = self.base_entry(kind, n, None) {
                Some(slot)
            } else if self.type_method(kind, n) {
                Some(self.native_descriptor(format!("@{n}")))
            } else {
                None
            };
            if let Some(v) = slot {
                attrs.put(n, v)
            }
        }
        attrs
    }
    pub(super) fn has_base_entry(&self, kind: &str, n: &str) -> bool {
        if kind == "range" {
            return matches!(
                n,
                "__len__" | "__iter__" | "__contains__" | "__getitem__" | "__reversed__"
            );
        }
        if !represented(kind) {
            return false;
        }
        if matches!(kind, "Task" | "Future") {
            return matches!(n, "__new__" | "__init__" | "__repr__") || self.type_method(kind, n);
        }
        if kind == "ReferenceType" {
            return matches!(
                n,
                "__new__" | "__init__" | "__repr__" | "__hash__" | "__call__" | "__eq__" | "__ne__"
            );
        }
        let seq = matches!(
            kind,
            "tuple"
                | "list"
                | "str"
                | "bytes"
                | "bytearray"
                | "dict"
                | "frozendict"
                | "set"
                | "frozenset"
        );
        match n {
            "__str__" => matches!(kind, "str" | "bytes" | "bytearray"),
            "__new__" | "__init__" | "__repr__" | "__hash__" | "__eq__" | "__ne__" | "__lt__"
            | "__gt__" | "__le__" | "__ge__" => true,
            "__or__" | "__ror__" => {
                matches!(kind, "dict" | "frozendict" | "set" | "frozenset" | "int")
            }
            "__and__" | "__rand__" | "__xor__" | "__rxor__" => {
                matches!(kind, "set" | "frozenset" | "int")
            }
            "__ior__" => matches!(kind, "dict" | "set"),
            "__iand__" | "__ixor__" | "__isub__" => kind == "set",
            "__len__" | "__iter__" | "__contains__" => seq,
            "__reversed__" => matches!(kind, "dict" | "frozendict" | "list"),
            "__getitem__" => kind == "GenericAlias" || seq && !matches!(kind, "set" | "frozenset"),
            "__setitem__" | "__delitem__" => matches!(kind, "list" | "dict" | "bytearray"),
            "__abs__" | "__neg__" | "__pos__" => matches!(kind, "int" | "float" | "complex"),
            "__invert__" | "__lshift__" | "__rlshift__" | "__rshift__" | "__rrshift__" => {
                kind == "int"
            }
            "__round__" => matches!(kind, "int" | "float"),
            "__bytes__" => kind == "bytes",
            "__index__" => kind == "int",
            "__int__" | "__float__" => matches!(kind, "int" | "float"),
            "__add__" | "__mul__" | "__rmul__" => matches!(
                kind,
                "int" | "float" | "complex" | "str" | "bytes" | "bytearray" | "tuple" | "list"
            ),
            "__iadd__" | "__imul__" => matches!(kind, "list" | "bytearray"),
            "__rsub__" | "__sub__" => {
                matches!(kind, "int" | "float" | "complex" | "set" | "frozenset")
            }
            "__radd__" | "__rtruediv__" | "__pow__" | "__rpow__" => {
                matches!(kind, "int" | "float" | "complex")
            }
            "__mod__" | "__rmod__" => {
                matches!(kind, "int" | "float" | "str" | "bytes" | "bytearray")
            }
            "__floordiv__" | "__rfloordiv__" => matches!(kind, "int" | "float"),
            "__format__" => matches!(kind, "str" | "int" | "float" | "complex"),
            "__getnewargs__" => matches!(
                kind,
                "str" | "int" | "float" | "complex" | "bytes" | "tuple"
            ),
            "__truediv__" => matches!(kind, "int" | "float" | "complex"),
            _ => self.type_method(kind, n),
        }
    }
    pub(super) fn base_entry(&self, kind: &str, n: &str, receiver: Option<&V>) -> Option<V> {
        if !self.has_base_entry(kind, n) {
            return None;
        }
        let target = format!("@base:{kind}:{n}");
        let function = self.native_descriptor(target);
        Some(match receiver {
            Some(obj) if n != "__new__" => V::bound(function, obj.clone()),
            _ => function,
        })
    }
    pub fn native_base_call(&mut self, obj: &V, method: &str, args: &[V], kw: &Kw) -> Py {
        let (kind, n) = method
            .split_once(':')
            .ok_or_else(|| ty("invalid built-in method"))?;
        if n == "__new__" {
            return self.construct_base(obj, kind, args, kw);
        }
        let data = obj.storage();
        if matches!(kind, "Task" | "Future")
            && matches!(data.obj(),Some(Obj::Future(f)) if kind=="Future"||f.borrow().task)
        {
            if n == "__init__" {
                return self.initialize_future(obj, args, kw);
            }
            if n == "__repr__" {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                return self.future_repr(obj).map(V::str);
            }
            if kind == "Future"
                && matches!(n, "set_result" | "set_exception")
                && data.type_name() == "Task"
            {
                return self.future_op(obj, n, args, kw);
            }
            return self.future_method(obj, n, args, kw);
        }
        if data.type_name() != kind && !(kind == "int" && data.type_name() == "bool") {
            return Err(ty(format!(
                "descriptor '{n}' for '{kind}' objects doesn't apply to a '{}' object",
                obj.type_name()
            )));
        }
        if matches!(n, "__buffer__" | "__release_buffer__") {
            return self.native_buffer_method(obj, n, args, kw);
        }
        if n == "__init__" {
            return self.initialize_base(obj, args, kw);
        }
        if kind == "property" && self.type_method(kind, n) {
            return self.property_call(obj, n, args, kw);
        }
        if kind == "super" && n == "__get__" {
            arity(n, args, 1, 2)?;
            no_kw(n, kw)?;
            if args[0].is_none() && args.get(1).is_none_or(V::is_none) {
                return Err(ty("__get__(None, None) is invalid"));
            }
            return self.bind_super(obj, &args[0]);
        }
        if n == "__bytes__" {
            arity(n, args, 0, 0)?;
            no_kw(n, kw)?;
            return Ok(data.clone());
        }
        if matches!(n, "__round__" | "__abs__") {
            arity(n, args, 0, usize::from(n == "__round__"))?;
            no_kw(n, kw)?;
            let values = std::iter::once(data.clone())
                .chain(args.iter().cloned())
                .collect::<Vec<_>>();
            return self.builtin_call(if n == "__abs__" { "abs" } else { "round" }, &values, kw);
        }
        if matches!(kind, "ReferenceType" | "GenericAlias") && n == "__call__" {
            return self.call(data, args, kw);
        }
        if kind == "GenericAlias" && n == "__mro_entries__" {
            return self.alias_bases(data, args, kw);
        }
        if data.is_dict()
            && matches!(n, "__eq__" | "__ne__")
            && args.len() == 1
            && !args[0].storage().is_dict()
        {
            return Ok(V::NOT_IMPL);
        }
        if kind == "partial" {
            match n {
                "__setstate__" => return self.partial_setstate(obj, args, kw),
                "__get__" | "__call__" => return self.method(obj, n, args, kw),
                _ => {}
            }
        }
        if matches!(data.obj(), Some(Obj::Iter(_))) {
            match n {
                "__iter__" => return Ok(obj.clone()),
                "__next__" | "__length_hint__" | "__setstate__" | "__copy__" => {
                    return self.method(data, n, args, kw);
                }
                _ => {}
            }
        }
        if matches!(data.obj(), Some(Obj::File(_))) {
            match n {
                "__setstate__" => return self.memory_setstate(obj, args, kw),
                "__enter__" => {
                    self.file_method(data, n, args, kw)?;
                    return Ok(obj.clone());
                }
                "__exit__" | "__next__" => return self.file_method(data, n, args, kw),
                "__iter__" => return Ok(obj.clone()),
                _ => {}
            }
        }
        // Views own the complete mapping, including the subclass and its finalizer.
        if data.is_dict() && matches!(n, "keys" | "items" | "values") {
            return self.dict_method(obj, n, args, kw);
        }
        if !(n.starts_with("__") && n.ends_with("__")) {
            return self.method(data, n, args, kw);
        }
        no_kw(n, kw)?;
        if matches!(n, "__pos__" | "__neg__" | "__invert__") {
            arity(n, args, 0, 0)?;
            return self.unary(
                match n {
                    "__pos__" => "+",
                    "__neg__" => "-",
                    _ => "~",
                },
                data,
            );
        }
        if data.is_set() || matches!(kind, "int" | "bool") {
            let op = match n {
                "__or__" | "__ror__" | "__ior__" => Some("|"),
                "__and__" | "__rand__" | "__iand__" => Some("&"),
                "__xor__" | "__rxor__" | "__ixor__" => Some("^"),
                "__lshift__" | "__rlshift__" => Some("<<"),
                "__rshift__" | "__rrshift__" => Some(">>"),
                "__sub__" | "__rsub__" | "__isub__" if data.is_set() => Some("-"),
                _ => None,
            };
            if let Some(op) = op {
                arity(n, args, 1, 1)?;
                let other = args[0].storage();
                if data.is_set() && !other.is_set()
                    || matches!(kind, "int" | "bool") && !other.is_int()
                {
                    return Ok(V::NOT_IMPL);
                }
                if n.starts_with("__i") {
                    self.inplace(op, data, other)?;
                    return Ok(obj.clone());
                }
                return if n.starts_with("__r") && n != "__rshift__" {
                    self.binary(op, other, data)
                } else {
                    self.binary(op, data, other)
                };
            }
        }
        if matches!(n, "__or__" | "__ror__" | "__ior__") && data.is_dict() {
            arity(n, args, 1, 1)?;
            if n == "__ior__" {
                self.update(data, &args[0], false)?;
                return Ok(obj.clone());
            }
            let other = args[0].storage();
            if !other.is_dict() {
                return Ok(V::NOT_IMPL);
            }
            return if n == "__or__" {
                self.binary("|", data, other)
            } else {
                self.binary("|", other, data)
            };
        }
        if matches!(
            n,
            "__ceil__" | "__floor__" | "__trunc__" | "__complex__" | "__alloc__"
        ) {
            return self.method(data, n, args, kw);
        }
        if kind == "complex"
            && matches!(
                n,
                "__eq__" | "__ne__" | "__lt__" | "__le__" | "__gt__" | "__ge__"
            )
        {
            arity(n, args, 1, 1)?;
            let other = args[0].storage();
            if !matches!(n, "__eq__" | "__ne__")
                || !(other.is_num() || matches!(other.obj(), Some(Obj::Complex(..))))
            {
                return Ok(V::NOT_IMPL);
            }
        }
        if n == "__format__" {
            arity(n, args, 1, 1)?;
            let spec = args[0].as_str()?;
            if spec.is_empty() {
                return self.text_result(obj, "str");
            }
            return self.format(data, 0, spec).map(V::str);
        }
        if n == "__getnewargs__" {
            arity(n, args, 0, 0)?;
            return Ok(V::tuple(match data.obj() {
                Some(Obj::Str(s)) => vec![V::str(s.as_ref())],
                Some(Obj::Complex(r, i)) => vec![V::float(*r), V::float(*i)],
                _ => vec![data.clone()],
            }));
        }
        if matches!(n, "__iadd__" | "__imul__") {
            arity(n, args, 1, 1)?;
            let result = self.inplace(if n == "__iadd__" { "+" } else { "*" }, data, &args[0])?;
            return Ok(if result.identical(data) {
                obj.clone()
            } else {
                result
            });
        }
        if let Some(op) = match n {
            "__radd__" => Some("+"),
            "__rsub__" => Some("-"),
            "__rmul__" => Some("*"),
            "__rtruediv__" => Some("/"),
            "__pow__" | "__rpow__" => Some("**"),
            "__mod__" | "__rmod__" => Some("%"),
            "__floordiv__" | "__rfloordiv__" => Some("//"),
            _ => None,
        } {
            if op == "**" && !(1..=2).contains(&args.len()) {
                return Err(ty(format!("expected 1 or 2 arguments, got {}", args.len())));
            }
            arity(n, args, 1, if op == "**" { 2 } else { 1 })?;
            if op == "%" && matches!(kind, "str" | "bytes" | "bytearray") {
                if n == "__rmod__" {
                    return Ok(V::NOT_IMPL);
                }
                return self.binary(op, data, &args[0]);
            }
            if n == "__rmul__" && matches!(kind, "str" | "bytes" | "bytearray" | "tuple" | "list") {
                let factor = V::big(self.index_integer(&args[0])?);
                return self.binary("*", data, &factor);
            }
            let (a, b) = if n.starts_with("__r") {
                (args[0].storage(), data)
            } else {
                (data, args[0].storage())
            };
            if let Some(modulus) = args.get(1).filter(|v| !v.is_none()) {
                return self.builtin_call("pow", &[a.clone(), b.clone(), modulus.clone()], kw);
            }
            return self.binary(op, a, b);
        }
        let count = match n {
            "__setitem__" => 2,
            "__getitem__" | "__delitem__" | "__contains__" | "__eq__" | "__ne__" | "__lt__"
            | "__le__" | "__gt__" | "__ge__" | "__add__" | "__sub__" | "__mul__"
            | "__truediv__" => 1,
            _ => 0,
        };
        arity(n, args, count, count)?;
        match n {
            "__len__" => Ok(V::int(self.length(data)? as i64)),
            "__reversed__" if kind == "range" => {
                self.builtin_call("reversed", std::slice::from_ref(obj), kw)
            }
            "__reversed__" => self.reverse_storage(obj),
            "__iter__" => self.base_iterator(obj),
            "__contains__" => self.contains(data, &args[0]).map(V::bool),
            "__getitem__" => self.inherited_item(obj, &args[0]),
            "__setitem__" => self.set_item(data, &args[0], &args[1]),
            "__delitem__" => self.del_item(data, &args[0]),
            "__repr__" if data.is_set() && obj.is_user() => {
                let name = obj.type_name();
                let text = self.repr(data)?;
                Ok(V::str(if data.map()?.len() == 0 {
                    format!("{name}()")
                } else if data.frozen() {
                    text.replacen("frozenset", name.as_ref(), 1)
                } else {
                    format!("{name}({text})")
                }))
            }
            "__repr__" => self.repr(data).map(V::str),
            "__str__" => self.string(data).map(V::str),
            "__hash__" => self.hash_value(data).map(V::int),
            "__int__" | "__index__" => self.construct("int", std::slice::from_ref(data), kw),
            "__float__" => self.construct("float", std::slice::from_ref(data), kw),
            "__eq__" | "__ne__" | "__lt__" | "__le__" | "__gt__" | "__ge__" => {
                let op = match n {
                    "__eq__" => "==",
                    "__ne__" => "!=",
                    "__lt__" => "<",
                    "__gt__" => ">",
                    "__le__" => "<=",
                    _ => ">=",
                };
                self.compare(op, data, args[0].storage())
            }
            "__add__" | "__sub__" | "__mul__" | "__truediv__" => {
                let op = match n {
                    "__add__" => "+",
                    "__sub__" => "-",
                    "__mul__" => "*",
                    _ => "/",
                };
                self.binary(op, data, args[0].storage())
            }
            _ => Err(attr_error(obj, n)),
        }
    }
}
