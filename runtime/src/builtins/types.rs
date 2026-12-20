use super::*;
impl Vm {
    pub fn init_builtins(&mut self) {
        self.define_type("object", &[], true);
        for n in [
            "type",
            "int",
            "float",
            "complex",
            "str",
            "bytes",
            "bytearray",
            "memoryview",
            "list",
            "tuple",
            "dict",
            "frozendict",
            "set",
            "frozenset",
            "slice",
            "range",
            "property",
            "staticmethod",
            "classmethod",
            "super",
            "enumerate",
            "zip",
            "filter",
            "map",
            "reversed",
            "sentinel",
        ] {
            self.define_type(n, &["object"], true)
        }
        self.define_type("bool", &["int"], true);
        for (kind, name) in [
            ("dict", "fromkeys"),
            ("frozendict", "fromkeys"),
            ("int", "from_bytes"),
            ("bytes", "fromhex"),
            ("bytearray", "fromhex"),
            ("float", "fromhex"),
            ("float", "from_number"),
            ("complex", "from_number"),
        ] {
            self.classes[kind].attrs().unwrap().put(
                name,
                V::new(Obj::ClassMethod(V::native(format!("@{name}")), V::dict())),
            );
        }
        for (kind, name) in [
            ("str", "maketrans"),
            ("bytes", "maketrans"),
            ("bytearray", "maketrans"),
            ("float", "__getformat__"),
            ("memoryview", "_from_flags"),
        ] {
            self.classes[kind].attrs().unwrap().put(
                name,
                V::new(Obj::Static(V::native(format!("{kind}.{name}")), V::dict())),
            );
        }
        for n in [
            "NoneType",
            "NotImplementedType",
            "ellipsis",
            "_buffer_wrapper",
            "module",
            "function",
            "method",
            "cell",
            "Segment",
            "KeyWrapper",
            "UCD",
            "GraphemeBreakIterator",
            "generator",
            "coroutine",
            "async_generator",
            "coroutine_wrapper",
            "FutureIter",
            "async_generator_asend",
            "async_generator_athrow",
            "anext_awaitable",
            "builtin_function_or_method",
            "method-wrapper",
            "method_descriptor",
            "wrapper_descriptor",
            "classmethod_descriptor",
            "member_descriptor",
            "getset_descriptor",
            "mappingproxy",
            "FrameLocalsProxy",
            "code",
            "iterator",
            "dict_keys",
            "dict_values",
            "dict_items",
            "Template",
            "Interpolation",
            "TemplateIter",
            "frame",
            "traceback",
            "lazy_import",
            "SimpleNamespace",
            "Random",
            "HASH",
            "_NativeXMLParser",
            "_SQLiteHandle",
            "_TLSHandle",
            "_NativeLoader",
            "_PackedStream",
            "_ZStream",
            "_MappedFile",
            "TypeVar",
            "TypeVarTuple",
            "ParamSpec",
            "TypeAliasType",
            "GenericAlias",
            "ParamSpecArgs",
            "ParamSpecKwargs",
            "partial",
            "ReferenceType",
            "ProxyType",
            "CallableProxyType",
            "_PlaceholderType",
            "Match",
            "Pattern",
            "SRE_Scanner",
            "Future",
        ] {
            self.define_type(n, &["object"], false);
        }
        for base in ["dict_keys", "dict_items", "dict_values"] {
            self.define_type(&format!("o{base}"), &[base], false);
        }
        for (base, subclasses) in [
            ("object", &["_IOBase"][..]),
            ("_IOBase", &["_TextIOBase", "_RawIOBase", "_BufferedIOBase"]),
            ("_RawIOBase", &["FileIO"]),
            ("_TextIOBase", &["StringIO", "TextIOWrapper"]),
            (
                "_BufferedIOBase",
                &[
                    "BytesIO",
                    "BufferedReader",
                    "BufferedWriter",
                    "BufferedRandom",
                ],
            ),
        ] {
            for &name in subclasses {
                self.define_type(name, &[base], false);
                self.classes[name]
                    .attrs()
                    .unwrap()
                    .put("__module__", V::str("_io"))
            }
        }
        for kind in ["bytes", "bytearray"] {
            let noun = if kind == "bytes" {
                "an immutable"
            } else {
                "a mutable"
            };
            self.classes[kind].attrs().unwrap().put("__doc__",V::str(format!("{kind}(iterable_of_ints) -> {kind}\n{kind}(string, encoding[, errors]) -> {kind}\n{kind}(bytes_or_buffer) -> {kind}\n{kind}(int) -> {kind} of size given by the parameter initialized with null bytes\n{kind}() -> empty {kind}\n\nConstruct {noun} sequence of bytes.")));
        }
        self.define_type("NoDefaultType", &["object"], false);
        self.classes["NoDefaultType"]
            .attrs()
            .unwrap()
            .put("__doc__", V::str("The type of the NoDefault singleton."));
        self.define_type("_ConstEvaluator", &["object"], false);
        self.classes["_ConstEvaluator"]
            .attrs()
            .unwrap()
            .put("__module__", V::str("_typing"));
        self.define_type("Union", &["object"], false);
        let union = self.classes.remove("Union").unwrap();
        union.attrs().unwrap().put("__module__", V::str("typing"));
        self.classes.insert("UnionType".into(), union);
        for name in [
            "TypeVar",
            "TypeVarTuple",
            "TypeAliasType",
            "ParamSpec",
            "ParamSpecArgs",
            "ParamSpecKwargs",
        ] {
            self.classes[name]
                .attrs()
                .unwrap()
                .put("__module__", V::str("typing"));
        }
        for &kind in iter::ITER_TYPES {
            self.define_type(kind, &["object"], false)
        }
        for &kind in iter::TOOL_TYPES {
            self.define_type(kind, &["object"], false);
            self.classes[kind]
                .attrs()
                .unwrap()
                .put("__module__", V::str("itertools"));
        }
        self.define_type("Task", &["Future"], false);
        for name in [
            "Future",
            "Task",
            "list",
            "tuple",
            "dict",
            "frozendict",
            "set",
            "frozenset",
            "slice",
            "memoryview",
            "classmethod",
            "staticmethod",
            "enumerate",
            "partial",
            "generator",
            "async_generator",
            "coroutine",
            "ReferenceType",
            "chain",
            "Match",
            "Pattern",
            "Template",
            "Interpolation",
        ] {
            self.classes[name].attrs().unwrap().put(
                "__class_getitem__",
                V::new(Obj::ClassMethod(V::native("@__class_getitem__"), V::dict())),
            );
        }
        let chain = self.classes["chain"].attrs().unwrap();
        chain.put(
            "from_iterable",
            V::new(Obj::ClassMethod(
                V::native("_itertools.from_iterable"),
                V::dict(),
            )),
        );
        for (kind, attrs) in [
            ("int", "real imag numerator denominator"),
            ("float", "real imag"),
            ("complex", "real imag"),
            ("property", "fget fset fdel __name__ __isabstractmethod__"),
            (
                "memoryview",
                "obj nbytes readonly itemsize format ndim shape strides suboffsets c_contiguous f_contiguous contiguous",
            ),
            ("range", "start stop step"),
            ("slice", "start stop step"),
            ("cell", "cell_contents"),
            ("BytesIO", "closed"),
            ("_TextIOBase", "encoding errors newlines"),
            ("StringIO", "closed line_buffering newlines"),
            ("partial", "func args keywords"),
            ("Pattern", "pattern flags groups groupindex"),
            ("Match", "re string regs pos endpos lastindex lastgroup"),
            ("ParamSpec", "args kwargs evaluate_default"),
            (
                "TypeVar",
                "evaluate_bound evaluate_constraints evaluate_default",
            ),
            ("TypeVarTuple", "evaluate_default"),
            ("TypeAliasType", "evaluate_value"),
            ("super", "__self__"),
            ("method", "__self__"),
            ("builtin_function_or_method", "__self__"),
            ("method_descriptor", "__objclass__"),
            ("getset_descriptor", "__objclass__"),
            ("member_descriptor", "__objclass__"),
            (
                "generator",
                "__name__ __qualname__ gi_yieldfrom gi_running gi_frame gi_suspended gi_code gi_state",
            ),
            (
                "coroutine",
                "__name__ __qualname__ cr_await cr_running cr_frame cr_code cr_suspended cr_state cr_origin",
            ),
            (
                "async_generator",
                "__name__ __qualname__ ag_await ag_frame ag_code ag_suspended ag_state ag_running",
            ),
            (
                "frame",
                "f_back f_locals f_lineno f_trace f_lasti f_globals f_builtins f_code f_trace_opcodes f_generator f_trace_lines",
            ),
            ("traceback", "tb_next tb_lineno tb_frame tb_lasti"),
        ] {
            let cls = &self.classes[kind];
            for name in attrs.split_whitespace() {
                cls.attrs().unwrap().put(
                    name,
                    V::new(Obj::Member(cls.clone(), name.into(), usize::MAX)),
                );
            }
        }
        for (kind, methods) in [
            ("code", "replace co_lines co_positions co_branches"),
            ("lazy_import", "resolve"),
        ] {
            let attrs = self.classes[kind].attrs().unwrap();
            for name in methods.split_whitespace() {
                attrs.put(name, self.native_descriptor(format!("@base:{kind}:{name}")));
            }
        }
        // Structural ABC checks inspect class dictionaries directly.
        for kind in iter::ITER_TYPES
            .iter()
            .chain(iter::TOOL_TYPES)
            .copied()
            .chain([
                "iterator",
                "reversed",
                "map",
                "filter",
                "enumerate",
                "zip",
                "generator",
            ])
        {
            let attrs = self.classes[kind].attrs().unwrap();
            for method in ["__iter__", "__next__"] {
                attrs.put(method, V::native(format!("@{method}")))
            }
        }
        for name in [
            "coroutine",
            "coroutine_wrapper",
            "generator",
            "async_generator",
            "async_generator_asend",
            "async_generator_athrow",
            "anext_awaitable",
        ] {
            let attrs = self.classes[name].attrs().unwrap();
            for attr in [
                "send",
                "throw",
                "close",
                "asend",
                "athrow",
                "aclose",
                "__iter__",
                "__next__",
                "__aiter__",
                "__anext__",
                "__await__",
            ] {
                if self.type_method(name, attr) {
                    let target =
                        if name == "coroutine" && matches!(attr, "send" | "throw" | "close") {
                            format!("@coroutine:{attr}")
                        } else {
                            format!("@{attr}")
                        };
                    attrs.put(attr, V::native(target))
                }
            }
        }
        for kind in [
            "TextIOWrapper",
            "BufferedReader",
            "BufferedWriter",
            "BufferedRandom",
            "FileIO",
        ] {
            let class = &self.classes[kind];
            for name in ["name", "mode"] {
                class.attrs().unwrap().put(
                    name,
                    V::new(Obj::Member(class.clone(), name.into(), usize::MAX)),
                );
            }
        }
        self.init_namespaces();
        self.classes["GenericAlias"]
            .attrs()
            .unwrap()
            .put("__module__", V::str("types"));
        let function = &self.classes["function"];
        for name in [
            "__code__",
            "__globals__",
            "__builtins__",
            "__closure__",
            "__defaults__",
            "__kwdefaults__",
            "__annotations__",
            "__annotate__",
            "__type_params__",
        ] {
            function.attrs().unwrap().put(
                name,
                V::new(Obj::Member(function.clone(), name.into(), usize::MAX)),
            );
        }
        let code = &self.classes["code"];
        for name in [
            "co_name",
            "co_qualname",
            "co_filename",
            "co_firstlineno",
            "co_argcount",
            "co_posonlyargcount",
            "co_kwonlyargcount",
            "co_flags",
            "co_cellvars",
            "co_freevars",
            "co_nlocals",
            "co_varnames",
            "co_consts",
            "co_names",
        ] {
            code.attrs().unwrap().put(
                name,
                V::new(Obj::Member(code.clone(), name.into(), usize::MAX)),
            );
        }
        for name in ["Template", "Interpolation", "TemplateIter"] {
            let attrs = self.classes[name].attrs().unwrap();
            attrs.put("__module__", V::str("string.templatelib"));
            if name == "Interpolation" {
                attrs.put(
                    "__match_args__",
                    V::tuple(
                        ["value", "expression", "conversion", "format_spec"]
                            .map(V::str)
                            .to_vec(),
                    ),
                );
            }
        }
        for &(n, parent) in fault::EXCEPTIONS {
            let public = !matches!(
                n,
                "Unsupported"
                    | "CancelledError"
                    | "JSONDecodeError"
                    | "StatisticsError"
                    | "InvalidStateError"
                    | "PatternError"
            );
            if n == "ExceptionGroup" {
                self.define_type(n, &["BaseExceptionGroup", "Exception"], public)
            } else {
                self.define_type(n, &[parent], public)
            }
        }
        self.init_exception_members();
        self.init_queue();
        for (name, parent) in [("Error", "ValueError"), ("Incomplete", "Exception")] {
            self.define_type(name, &[parent], false);
            self.classes[name]
                .attrs()
                .unwrap()
                .put("__module__", V::str("binascii"));
        }
        self.define_type("error", &["Exception"], false);
        self.classes["error"]
            .attrs()
            .unwrap()
            .put("__module__", V::str("struct"));
        self.define_type("UnsupportedOperation", &["OSError", "ValueError"], false);
        self.classes["UnsupportedOperation"]
            .attrs()
            .unwrap()
            .put("__module__", V::str("io"));
        self.builtins
            .put("IOError", self.classes["OSError"].clone());
        self.builtins
            .put("EnvironmentError", self.classes["OSError"].clone());
        self.builtins.put("None", V::NONE);
        self.builtins.put("True", V::TRUE);
        self.builtins.put("False", V::FALSE);
        self.builtins.put("NotImplemented", V::NOT_IMPL);
        self.builtins.put("__debug__", V::TRUE);
        self.builtins.put("Ellipsis", V::ellipsis());
        for n in [
            "breakpoint",
            "print",
            "input",
            "len",
            "iter",
            "next",
            "sum",
            "abs",
            "min",
            "max",
            "sorted",
            "all",
            "any",
            "round",
            "divmod",
            "pow",
            "ord",
            "chr",
            "repr",
            "ascii",
            "format",
            "id",
            "hash",
            "hex",
            "bin",
            "oct",
            "open",
            "isinstance",
            "issubclass",
            "callable",
            "getattr",
            "setattr",
            "delattr",
            "hasattr",
            "globals",
            "locals",
            "vars",
            "dir",
            "__import__",
            "__lazy_import__",
            "eval",
            "exec",
            "compile",
            "exit",
            "quit",
            "aiter",
            "anext",
        ] {
            self.builtins.put(n, V::native(n));
        }
    }
    pub fn construct(&mut self, name: &str, args: &[V], kw: &Kw) -> Py {
        let none = V::NONE;
        let first = args.first().unwrap_or(&none);
        if iter::TOOL_TYPES.contains(&name) {
            return self.make_tool(name, args, kw);
        }
        if name == "SimpleQueue" {
            no_kw(name, kw)?;
            arity(name, args, 0, 0)?;
            return Ok(V::new(Obj::Queue(RefCell::default())));
        }
        if name == "traceback" {
            return self.new_traceback(args, kw);
        }
        if name == "cell" {
            arity(name, args, 0, 1)?;
            no_kw(name, kw)?;
            return Ok(V::cell(args.first().cloned().unwrap_or(V::UNBOUND)));
        }
        if name == "module" {
            let [name, doc] = named("module", args, kw, ["name", "doc"], 1)?;
            let name = name.unwrap().as_str()?;
            let attrs = V::dict();
            attrs.put("__name__", V::str(name));
            attrs.put("__doc__", doc.cloned().unwrap_or_default());
            for key in ["__loader__", "__package__", "__spec__"] {
                attrs.put(key, V::NONE)
            }
            return Ok(V::new(Obj::Module {
                name: name.into(),
                attrs,
                class: RefCell::default(),
            }));
        }
        if name == "function" {
            return self.function_from_code(args, kw);
        }
        if name == "NoDefaultType" {
            arity(name, args, 0, 0)?;
            no_kw(name, kw)?;
            return Ok(self.no_default.clone());
        }
        if name == "_ConstEvaluator" {
            return Err(ty("cannot create '_typing._ConstEvaluator' instances"));
        }
        if name == "Union" {
            return Err(ty("cannot create 'typing.Union' instances"));
        }
        if name == "GenericAlias" {
            arity(name, args, 2, 2)?;
            no_kw(name, kw)?;
            return self.generic_alias(&args[0], &args[1]);
        }
        if name == "ReferenceType" {
            return self.make_weakref(args, kw, false);
        }
        if matches!(name, "ProxyType" | "CallableProxyType") {
            return Err(ty(format!("cannot create 'weakref.{name}' instances")));
        }
        if name == "_PlaceholderType" {
            arity(name, args, 0, 0)?;
            no_kw(name, kw)?;
            return Ok(self.placeholder.clone());
        }
        if name == "partial" {
            return self.utility_call("_functools.partial", args, kw);
        }
        if matches!(name, "StringIO" | "BytesIO") {
            return self.memory_file(args, kw, name == "BytesIO");
        }
        if name == "Random" {
            let rng = stdlib::random::generator();
            self.random_method(&rng, "seed", args, kw)?;
            return Ok(rng);
        }
        if matches!(
            name,
            "SimpleNamespace"
                | "TypeVar"
                | "TypeVarTuple"
                | "ParamSpec"
                | "ParamSpecArgs"
                | "ParamSpecKwargs"
                | "TypeAliasType"
        ) {
            return self.typing_call(name, args, kw);
        }
        if matches!(name, "Template" | "Interpolation" | "sentinel") {
            return self.template_call(name, args, kw);
        }
        if matches!(name, "Task" | "Future") {
            return self.async_builtin(name, args, kw);
        }
        if !matches!(
            name,
            "memoryview"
                | "int"
                | "str"
                | "dict"
                | "frozendict"
                | "bytes"
                | "bytearray"
                | "enumerate"
                | "zip"
                | "map"
                | "complex"
                | "property"
                | "type"
        ) {
            no_kw(name, kw)?;
        }
        match name {
            "int" => {
                arity(name, args, 0, 2)?;
                keywords(name, kw, &["base"])?;
                if kw.contains_key("base") && args.len() == 2 {
                    return Err(ty("int() got multiple values for argument 'base'"));
                }
                let radix = args
                    .get(1)
                    .or_else(|| kw.get("base"))
                    .map(|v| self.index_integer(v))
                    .transpose()?
                    .map(|n| n.to_i64().unwrap_or(-1));
                if radix.is_some_and(|r| r != 0 && !(2..=36).contains(&r)) {
                    return Err(value_error("int() base must be >= 2 and <= 36, or 0"));
                }
                if args.is_empty() {
                    return if radix.is_none() {
                        Ok(V::int(0))
                    } else {
                        Err(ty("int() missing string argument"))
                    };
                }
                if radix.is_none()
                    && first.is_user()
                    && let Some(func) = self.special(first, "__int__")?
                {
                    let result = self.call0(&func)?;
                    let Some(n) = result.storage().integer() else {
                        return Err(ty(format!(
                            "__int__ returned non-int (type {})",
                            result.type_name()
                        )));
                    };
                    if result.type_name() != "int" {
                        self.warn("DeprecationWarning",&format!("__int__ returned non-int (type {}). Returning a strict subclass of int is deprecated.",result.type_name()),1)?;
                    }
                    return Ok(V::big(n));
                }
                if let Some(s) = first.text() {
                    return self.parse_int(s, radix.unwrap_or(10));
                }
                if matches!(
                    first.storage().obj(),
                    Some(Obj::Bytes(_) | Obj::ByteArray(_))
                ) || radix.is_none() && first.is_buffer()
                {
                    let data = methods::binary::bytes_data(first)?;
                    let base = radix.unwrap_or(10);
                    if data.is_ascii() {
                        let parsed = self.parse_int(std::str::from_utf8(&data).unwrap(), base);
                        if !matches!(&parsed,Err(e) if e.fault().and_then(|f|f.first().text().map(|s|s.starts_with("invalid literal"))).unwrap_or(false))
                        {
                            return parsed;
                        }
                    }
                    return Err(value_error(format!(
                        "invalid literal for int() with base {base}: {}",
                        self.repr(first)?
                    )));
                }
                if radix.is_some() {
                    return Err(ty("int() can't convert non-string with explicit base"));
                }
                if first.type_name() == "int" && first.is_int() {
                    return Ok(first.clone());
                }
                if let Some(i) = first.integer() {
                    return Ok(V::big(i));
                }
                if let Some(Obj::Float(x)) = first.obj() {
                    if x.is_nan() {
                        return Err(value_error("cannot convert float NaN to integer"));
                    }
                    return BigInt::from_f64(*x)
                        .map(V::big)
                        .ok_or_else(|| overflow("cannot convert float infinity to integer"));
                }
                if first.is_user()
                    && self
                        .class_lookup(&self.type_of(first)?, "__index__")
                        .is_some()
                {
                    return self.index_integer(first).map(V::big);
                }
                if let Some(data) = first.payload() {
                    return self.construct("int", std::slice::from_ref(data), kw);
                }
                Err(ty(format!(
                    "int() argument must be a string, a bytes-like object or a real number, not '{}'",
                    first.type_name()
                )))
            }
            "float" => {
                arity(name, args, 0, 1)?;
                if args.is_empty() {
                    return Ok(V::float(0.0));
                }
                self.parse_float(first)
            }
            "complex" => self.make_complex(args, kw),
            "str" => self.str_call(args, kw),
            "bool" => {
                arity(name, args, 0, 1)?;
                Ok(V::bool(!args.is_empty() && self.truth(first)?))
            }
            "list" | "tuple" => {
                arity(name, args, 0, 1)?;
                if name == "tuple" && matches!(first.obj(), Some(Obj::Tuple(_))) {
                    return Ok(first.clone());
                }
                let v = if args.is_empty() {
                    vec![]
                } else {
                    self.collect_sequence(first)?
                };
                Ok(if name == "list" {
                    V::list(v)
                } else {
                    V::tuple(v)
                })
            }
            "dict" | "frozendict" => {
                arity(name, args, 0, 1)?;
                if name == "frozendict"
                    && kw.is_empty()
                    && matches!(first.obj(), Some(Obj::Dict(_, true)))
                {
                    return Ok(first.clone());
                }
                let m = V::new(Obj::Dict(Box::default(), name == "frozendict"));
                if !args.is_empty() {
                    self.update(&m, first, false)?;
                }
                for (k, v) in kw {
                    m.put(k, v.clone())
                }
                Ok(m)
            }
            "set" | "frozenset" => {
                arity(name, args, 0, 1)?;
                if name == "frozenset" && matches!(first.obj(), Some(Obj::Set(_, true))) {
                    return Ok(first.clone());
                }
                let m = V::set(name == "frozenset");
                if !args.is_empty() {
                    self.update(&m, first, false)?;
                }
                Ok(m)
            }
            "memoryview" => {
                let [arg] = named(name, args, kw, ["object"], 1)?;
                self.memoryview(arg.unwrap())
            }
            "bytes" | "bytearray" => self.make_bytes(name == "bytearray", args, kw),
            "range" => {
                if args.is_empty() {
                    return Err(ty("range expected at least 1 argument, got 0"));
                }
                if args.len() > 3 {
                    return Err(ty(format!(
                        "range expected at most 3 arguments, got {}",
                        args.len()
                    )));
                }
                let mut ns = vec![];
                for a in args {
                    ns.push(self.index_integer(a)?)
                }
                let (a, b) = if ns.len() == 1 {
                    (BigInt::zero(), ns[0].clone())
                } else {
                    (ns[0].clone(), ns[1].clone())
                };
                let step = ns.get(2).cloned().unwrap_or_else(BigInt::one);
                if step.is_zero() {
                    return Err(value_error("range() arg 3 must not be zero"));
                }
                Ok(V::range(a, b, step))
            }
            "slice" => {
                arity(name, args, 1, 3)?;
                Ok(V::new(if args.len() == 1 {
                    Obj::Slice(V::NONE, first.clone(), V::NONE)
                } else {
                    Obj::Slice(
                        first.clone(),
                        args[1].clone(),
                        args.get(2).cloned().unwrap_or_default(),
                    )
                }))
            }
            "method" => {
                arity(name, args, 2, 2)?;
                if args[1].is_none() {
                    return Err(ty("instance must not be None"));
                }
                Ok(V::bound(first.clone(), args[1].clone()))
            }
            "FrameLocalsProxy" => {
                arity(name, args, 1, 1)?;
                no_kw(name, kw)?;
                if let Some(Obj::Record { kind, .. }) = first.obj()
                    && kind == "frame"
                {
                    let locals = self.get_attr(first, "f_locals")?;
                    if let Some(Obj::FrameLocals(env)) = locals.obj() {
                        return Ok(env.locals_proxy());
                    }
                }
                Err(ty(
                    "FrameLocalsProxy() requires a Python frame with local storage",
                ))
            }
            "mappingproxy" => {
                arity(name, args, 1, 1)?;
                if matches!(first.storage().obj(), Some(Obj::Tuple(_) | Obj::List(_)))
                    || !(first.storage().is_dict()
                        || matches!(
                            first.obj(),
                            Some(
                                Obj::Proxy(_)
                                    | Obj::FrameLocals(_)
                                    | Obj::Range(..)
                                    | Obj::Str(_)
                                    | Obj::Bytes(_)
                                    | Obj::ByteArray(_)
                                    | Obj::Memory(_)
                            )
                        )
                        || first.is_user() && self.special(first, "__getitem__")?.is_some())
                {
                    return Err(ty(format!(
                        "mappingproxy() argument must be a mapping, not {}",
                        first.type_name()
                    )));
                }
                Ok(V::new(Obj::Proxy(first.clone())))
            }
            "type" => {
                if args.len() == 1 {
                    no_kw(name, kw)?;
                    return self.type_of(first);
                }
                self.type_new(&self.classes["type"].clone(), args, kw)
            }
            "object" => {
                arity(name, args, 0, 0)?;
                self.allocate_instance(&self.builtin("object")?)
            }
            "property" => self.new_property(args, kw),
            "staticmethod" | "classmethod" => {
                arity(name, args, 1, 1)?;
                self.wrap_method(first.clone(), name == "staticmethod")
            }
            "super" => {
                let proxy = V::new(Obj::Super(RefCell::default()));
                self.init_super(&proxy, args, kw)?;
                Ok(proxy)
            }
            "zip" | "map" => {
                keywords(name, kw, &["strict"])?;
                let strict = if let Some(x) = kw.get("strict") {
                    self.truth(x)?
                } else {
                    false
                };
                if name == "map" {
                    arity(name, args, 2, usize::MAX)?
                }
                let iterables = &args[usize::from(name == "map")..];
                let its = iterables
                    .iter()
                    .map(|v| self.iter(v))
                    .collect::<Py<Vec<_>>>()?;
                Ok(V::iterator(if name == "map" {
                    I::Map(first.clone(), its, strict)
                } else {
                    I::Zip(its, strict)
                }))
            }
            "enumerate" => {
                let [source, start] = named(name, args, kw, ["iterable", "start"], 1)?;
                let start = start
                    .map(|v| self.index_integer(v))
                    .transpose()?
                    .unwrap_or_default();
                Ok(V::iterator(I::Enumerate(
                    self.iter(source.unwrap())?,
                    start,
                )))
            }
            "filter" => {
                arity(name, args, 2, 2)?;
                Ok(V::iterator(I::Filter(first.clone(), self.iter(&args[1])?)))
            }
            "reversed" => {
                arity(name, args, 1, 1)?;
                if let Some(target) = first.proxy_value()? {
                    return self.construct(name, &[target], kw);
                }
                if let Some(Obj::FrameLocals(env)) = first.obj() {
                    return self.proxy_methods(first, env, "__reversed__", &[], kw);
                }
                if let Some(Obj::Proxy(d)) = first.obj() {
                    return self.construct("reversed", std::slice::from_ref(d), kw);
                }
                if (first.is_user() || first.class_name().is_some())
                    && let Some(m) = self.special(first, "__reversed__")?
                {
                    return self.call0(&m);
                }
                if matches!(
                    first.storage().obj(),
                    Some(Obj::List(_) | Obj::View(..) | Obj::Dict(..))
                ) {
                    return self.reverse_storage(first);
                }
                if let Some(Obj::Range(range)) = first.obj() {
                    let [a, b, step] = range.as_ref();
                    let len = sequence::range_len(a, b, step);
                    let stop = a - step;
                    return Ok(V::iterator(I::Range {
                        next: &stop + len * step,
                        stop,
                        step: -step,
                    }));
                }
                if first.is_set()
                    || first.is_user()
                        && first.payload().is_none()
                        && self.special(first, "__getitem__")?.is_none()
                {
                    return Err(ty(format!(
                        "'{}' object is not reversible",
                        first.type_name()
                    )));
                }
                Ok(V::iterator(I::Sequence {
                    source: first.clone(),
                    pos: self.length(first)?,
                    reverse: true,
                }))
            }
            "NoneType" | "NotImplementedType" | "ellipsis" => {
                arity(name, args, 0, 0)?;
                Ok(match name {
                    "NotImplementedType" => V::NOT_IMPL,
                    "ellipsis" => V::ellipsis(),
                    _ => V::NONE,
                })
            }
            _ => Err(ty(format!("cannot create '{name}' instances"))),
        }
    }
}
