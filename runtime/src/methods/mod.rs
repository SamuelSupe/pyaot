pub(crate) mod binary;
mod bytes;
mod containers;
mod text;
use super::*;
impl Vm {
    pub fn type_method(&self, kind: &str, name: &str) -> bool {
        let kind = if kind.starts_with("odict_") {
            &kind[1..]
        } else {
            kind
        };
        if iter::TOOL_TYPES.contains(&kind) {
            return matches!(name, "__iter__" | "__next__")
                || kind == "repeat" && name == "__length_hint__"
                || kind == "_tee" && name == "__copy__";
        }
        if iter::ITER_TYPES.contains(&kind)
            || matches!(
                kind,
                "iterator"
                    | "TemplateIter"
                    | "GraphemeBreakIterator"
                    | "reversed"
                    | "map"
                    | "enumerate"
                    | "filter"
                    | "zip"
            )
        {
            return match name {
                "__iter__" | "__next__" => true,
                "__length_hint__" => !matches!(
                    kind,
                    "enumerate" | "map" | "filter" | "zip" | "callable_iterator"
                ),
                "__setstate__" => matches!(
                    kind,
                    "iterator"
                        | "range_iterator"
                        | "longrange_iterator"
                        | "list_iterator"
                        | "list_reverseiterator"
                        | "tuple_iterator"
                        | "str_iterator"
                        | "str_ascii_iterator"
                        | "bytes_iterator"
                        | "bytearray_iterator"
                        | "reversed"
                        | "zip"
                        | "map"
                ),
                _ => false,
            };
        }
        match kind {
            "object" => matches!(
                name,
                "__sizeof__"
                    | "__dir__"
                    | "__format__"
                    | "__getstate__"
                    | "__reduce__"
                    | "__reduce_ex__"
                    | "__init__"
                    | "__new__"
                    | "__getattribute__"
                    | "__setattr__"
                    | "__delattr__"
                    | "__init_subclass__"
                    | "__repr__"
                    | "__str__"
                    | "__hash__"
                    | "__eq__"
                    | "__ne__"
                    | "__lt__"
                    | "__gt__"
                    | "__le__"
                    | "__ge__"
            ),
            "dict_keys" | "dict_items" => {
                matches!(name, "isdisjoint" | "__contains__" | "__reversed__")
            }
            "dict_values" => name == "__reversed__",
            "SimpleQueue" => matches!(
                name,
                "put" | "put_nowait" | "get" | "get_nowait" | "qsize" | "empty"
            ),
            "_IOBase" | "_TextIOBase" | "_RawIOBase" | "_BufferedIOBase" => {
                matches!(
                    name,
                    "__enter__"
                        | "__exit__"
                        | "__iter__"
                        | "__next__"
                        | "readable"
                        | "writable"
                        | "seekable"
                        | "seek"
                        | "tell"
                        | "flush"
                        | "close"
                        | "readline"
                        | "readlines"
                        | "writelines"
                        | "fileno"
                        | "isatty"
                        | "truncate"
                ) || kind != "_IOBase" && matches!(name, "read" | "write")
                    || matches!(kind, "_RawIOBase" | "_BufferedIOBase") && name == "readinto"
            }
            "mappingproxy" => object::namespaces::PROXY_METHODS.contains(&name),
            "SimpleNamespace" => name == "__replace__",
            "FrameLocalsProxy" => matches!(
                name,
                "__getitem__"
                    | "__iter__"
                    | "__reversed__"
                    | "__contains__"
                    | "__setitem__"
                    | "__delitem__"
                    | "__len__"
                    | "__ior__"
                    | "copy"
                    | "items"
                    | "keys"
                    | "values"
                    | "pop"
                    | "get"
                    | "setdefault"
                    | "update"
            ),
            "dict" | "frozendict" => {
                matches!(
                    name,
                    "items" | "keys" | "values" | "copy" | "get" | "fromkeys"
                ) || kind == "dict"
                    && matches!(name, "pop" | "popitem" | "update" | "setdefault" | "clear")
            }
            "list" => matches!(
                name,
                "append"
                    | "extend"
                    | "count"
                    | "index"
                    | "sort"
                    | "reverse"
                    | "insert"
                    | "copy"
                    | "clear"
                    | "pop"
                    | "remove"
            ),
            "tuple" | "range" => matches!(name, "index" | "count"),
            "set" | "frozenset" => {
                matches!(
                    name,
                    "union"
                        | "intersection"
                        | "difference"
                        | "symmetric_difference"
                        | "copy"
                        | "issubset"
                        | "issuperset"
                        | "isdisjoint"
                ) || kind == "set"
                    && matches!(
                        name,
                        "add"
                            | "clear"
                            | "pop"
                            | "discard"
                            | "remove"
                            | "update"
                            | "intersection_update"
                            | "difference_update"
                            | "symmetric_difference_update"
                    )
            }
            "str" => matches!(
                name,
                "strip"
                    | "lstrip"
                    | "rstrip"
                    | "split"
                    | "rsplit"
                    | "splitlines"
                    | "join"
                    | "upper"
                    | "lower"
                    | "casefold"
                    | "title"
                    | "swapcase"
                    | "capitalize"
                    | "startswith"
                    | "endswith"
                    | "replace"
                    | "removeprefix"
                    | "removesuffix"
                    | "count"
                    | "find"
                    | "index"
                    | "rfind"
                    | "rindex"
                    | "partition"
                    | "rpartition"
                    | "format"
                    | "format_map"
                    | "isalpha"
                    | "isalnum"
                    | "isspace"
                    | "isnumeric"
                    | "isdigit"
                    | "isdecimal"
                    | "islower"
                    | "isupper"
                    | "isascii"
                    | "isidentifier"
                    | "isprintable"
                    | "istitle"
                    | "ljust"
                    | "rjust"
                    | "center"
                    | "zfill"
                    | "encode"
                    | "expandtabs"
                    | "translate"
            ),
            "memoryview" => matches!(
                name,
                "__buffer__"
                    | "__release_buffer__"
                    | "__hash__"
                    | "release"
                    | "__enter__"
                    | "__exit__"
                    | "tobytes"
                    | "tolist"
                    | "toreadonly"
                    | "cast"
                    | "hex"
                    | "count"
                    | "index"
            ),
            "bytes" | "bytearray" => {
                name == "__buffer__"
                    || kind == "bytearray" && name == "__release_buffer__"
                    || matches!(
                        name,
                        "decode"
                            | "hex"
                            | "translate"
                            | "strip"
                            | "lstrip"
                            | "rstrip"
                            | "split"
                            | "rsplit"
                            | "splitlines"
                            | "join"
                            | "upper"
                            | "lower"
                            | "title"
                            | "swapcase"
                            | "capitalize"
                            | "startswith"
                            | "endswith"
                            | "replace"
                            | "removeprefix"
                            | "removesuffix"
                            | "count"
                            | "find"
                            | "index"
                            | "rfind"
                            | "rindex"
                            | "partition"
                            | "rpartition"
                            | "isalpha"
                            | "isalnum"
                            | "isspace"
                            | "isdigit"
                            | "islower"
                            | "isupper"
                            | "isascii"
                            | "istitle"
                            | "ljust"
                            | "rjust"
                            | "center"
                            | "zfill"
                            | "expandtabs"
                    )
                    || kind == "bytearray"
                        && matches!(
                            name,
                            "__alloc__"
                                | "append"
                                | "extend"
                                | "clear"
                                | "pop"
                                | "remove"
                                | "reverse"
                                | "insert"
                                | "resize"
                                | "take_bytes"
                                | "copy"
                        )
            }
            "int" | "bool" => matches!(
                name,
                "bit_length"
                    | "bit_count"
                    | "to_bytes"
                    | "as_integer_ratio"
                    | "conjugate"
                    | "is_integer"
                    | "__floor__"
                    | "__ceil__"
                    | "__trunc__"
            ),
            "float" => matches!(
                name,
                "is_integer"
                    | "as_integer_ratio"
                    | "conjugate"
                    | "hex"
                    | "__floor__"
                    | "__ceil__"
                    | "__trunc__"
            ),
            "complex" => matches!(name, "conjugate" | "__complex__"),
            "TypeVar" | "TypeVarTuple" | "ParamSpec" => matches!(
                name,
                "has_default" | "__typing_subst__" | "__typing_prepare_subst__"
            ),
            "frame" => name == "clear",
            "slice" => name == "indices",
            "getset_descriptor" | "member_descriptor" => {
                matches!(name, "__get__" | "__set__" | "__delete__")
            }
            "property" => matches!(
                name,
                "__set_name__"
                    | "getter"
                    | "setter"
                    | "deleter"
                    | "__get__"
                    | "__set__"
                    | "__delete__"
            ),
            "super" | "classmethod" | "classmethod_descriptor" => name == "__get__",
            "wrapper_descriptor" | "method_descriptor" => matches!(name, "__get__" | "__call__"),
            "method-wrapper" => name == "__call__",
            "staticmethod" | "function" => matches!(name, "__get__" | "__call__"),
            "partial" => matches!(name, "__get__" | "__call__" | "__setstate__"),
            "_ConstEvaluator" => name == "__call__",
            "GenericAlias" => matches!(name, "__call__" | "__mro_entries__"),
            "method"
            | "ReferenceType"
            | "builtin_function_or_method"
            | "NewType"
            | "KeyWrapper" => name == "__call__",
            "Task" | "Future" => {
                matches!(
                    name,
                    "_make_cancelled_error"
                        | "__iter__"
                        | "__init__"
                        | "set_result"
                        | "set_exception"
                        | "result"
                        | "exception"
                        | "done"
                        | "cancelled"
                        | "cancel"
                        | "add_done_callback"
                        | "remove_done_callback"
                        | "get_loop"
                        | "__await__"
                ) || kind == "Task"
                    && matches!(
                        name,
                        "get_stack"
                            | "print_stack"
                            | "get_coro"
                            | "get_context"
                            | "get_name"
                            | "set_name"
                            | "cancelling"
                            | "uncancel"
                    )
            }
            "SRE_Scanner" => matches!(name, "search" | "match" | "prefixmatch"),
            "Pattern" => matches!(
                name,
                "__copy__"
                    | "__deepcopy__"
                    | "scanner"
                    | "match"
                    | "prefixmatch"
                    | "fullmatch"
                    | "search"
                    | "findall"
                    | "finditer"
                    | "split"
                    | "sub"
                    | "subn"
            ),
            "Match" => matches!(
                name,
                "__copy__"
                    | "__deepcopy__"
                    | "group"
                    | "groups"
                    | "groupdict"
                    | "start"
                    | "end"
                    | "span"
                    | "expand"
            ),
            "Random" => stdlib::random::METHODS
                .split_whitespace()
                .any(|s| s == name),
            "HASH" => matches!(name, "copy" | "digest" | "hexdigest" | "update"),
            "generator" => matches!(name, "__iter__" | "__next__" | "send" | "throw" | "close"),
            "async_generator_asend"
            | "async_generator_athrow"
            | "anext_awaitable"
            | "FutureIter"
            | "coroutine_wrapper" => {
                matches!(name, "__iter__" | "__next__" | "send" | "throw" | "close")
                    || name == "__await__" && !matches!(kind, "FutureIter" | "coroutine_wrapper")
            }
            "coroutine" => matches!(name, "__await__" | "send" | "throw" | "close"),
            "async_generator" => matches!(
                name,
                "__aiter__" | "__anext__" | "asend" | "athrow" | "aclose"
            ),
            "FileIO" | "TextIOWrapper" | "BufferedWriter" | "BufferedReader" | "BufferedRandom"
            | "StringIO" | "BytesIO" => {
                matches!(
                    name,
                    "_checkClosed"
                        | "_checkReadable"
                        | "_checkWritable"
                        | "_checkSeekable"
                        | "fileno"
                        | "truncate"
                        | "__enter__"
                        | "__exit__"
                        | "__iter__"
                        | "__next__"
                        | "read"
                        | "readline"
                        | "readlines"
                        | "write"
                        | "writelines"
                        | "tell"
                        | "seek"
                        | "close"
                        | "flush"
                        | "readable"
                        | "writable"
                        | "seekable"
                        | "isatty"
                ) || name == "getbuffer" && kind == "BytesIO"
                    || name == "readinto"
                        && matches!(
                            kind,
                            "FileIO" | "BytesIO" | "BufferedReader" | "BufferedRandom"
                        )
                    || matches!(name, "getvalue" | "__setstate__" | "detach")
                        && matches!(kind, "StringIO" | "BytesIO")
                    || matches!(name, "read1" | "readinto1")
                        && matches!(kind, "BytesIO" | "BufferedReader" | "BufferedRandom")
            }
            _ => false,
        }
    }
    pub fn has_native_method(&self, x: &V, n: &str) -> bool {
        !x.is_user() && self.type_method(&x.type_name(), n)
    }
    pub fn method(&mut self, o: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        if matches!(n, "__buffer__" | "__release_buffer__") {
            return self.native_buffer_method(o, n, args, kw);
        }
        if let Some(Obj::Queue(q)) = o.storage().obj()
            && self.type_method("SimpleQueue", n)
        {
            return self.queue_method(q, n, args, kw);
        }
        if n == "__mro_entries__" && o.storage().type_name() == "GenericAlias" {
            return self.alias_bases(o.storage(), args, kw);
        }
        if n == "__replace__" && o.namespace().is_some() {
            return self.replace_namespace(o, args, kw);
        }
        if matches!(n, "__or__" | "__ror__") && o.class_name().is_some() {
            no_kw(n, kw)?;
            arity(n, args, 1, 1)?;
            let other = &args[0];
            if !other.type_expression() && !other.is_none() {
                return Ok(V::NOT_IMPL);
            }
            return if n == "__or__" {
                self.union_type(o, other)
            } else {
                self.union_type(other, o)
            };
        }
        if n == "__class_getitem__" && o.class_name().is_some() {
            no_kw(n, kw)?;
            arity(n, args, 1, 1)?;
            return self.generic_alias(o, &args[0]);
        }
        if let Some(Obj::Proxy(mapping)) = o.obj()
            && self.type_method("mappingproxy", n)
        {
            return self.proxy_entry(o, mapping, n, args, kw);
        }
        if let Some(Obj::FrameLocals(env)) = o.obj()
            && self.type_method("FrameLocalsProxy", n)
        {
            return self.proxy_methods(o, env, n, args, kw);
        }
        if n == "resolve" && matches!(o.obj(), Some(Obj::Lazy(..))) {
            no_kw(n, kw)?;
            arity(n, args, 0, 0)?;
            return self.resolve_lazy(o);
        }
        if matches!(n, "co_lines" | "co_positions" | "co_branches")
            && matches!(o.obj(), Some(Obj::Code { .. }))
        {
            return self.code_positions(o, n, args, kw);
        }
        if n == "replace" && matches!(o.obj(), Some(Obj::Code { .. })) {
            return self.code_replace(o, args, kw);
        }
        if n == "fromkeys" && o.class_name().is_some() {
            return self.mapping_fromkeys(o, args, kw);
        }
        if matches!(n, "from_number" | "fromhex") && o.class_name().is_some() {
            let kind = if self.subtype(o, &self.classes["complex"]) {
                "complex"
            } else if self.subtype(o, &self.classes["bytes"]) {
                "bytes"
            } else if self.subtype(o, &self.classes["bytearray"]) {
                "bytearray"
            } else {
                "float"
            };
            let value = self.standard(&format!("{kind}.{n}"), args, kw)?;
            if o.identical(&self.classes[kind]) {
                return Ok(value);
            }
            return self.call1(o, &value);
        }
        if n == "from_bytes" && o.class_name().is_some() {
            let value = self.standard("int.from_bytes", args, kw)?;
            if o.identical(&self.classes["int"]) {
                return Ok(value);
            }
            return self.call1(o, &value);
        }
        if let Some(op) = n.strip_prefix("coroutine:") {
            if !matches!(o.obj(),Some(Obj::Generator(g)) if g.coroutine) {
                return Err(ty("expected a coroutine object"));
            }
            return self.method(o, op, args, kw);
        }
        if let Some(op) = n.strip_prefix("exception:") {
            return self.exception_method(o, op, args, kw);
        }
        if matches!(n, "__instancecheck__" | "__subclasscheck__") {
            arity(n, args, 1, 1)?;
            no_kw(n, kw)?;
            if o.class_name().is_none() {
                return Err(ty("descriptor requires a type"));
            }
            if n == "__subclasscheck__" {
                return self.abstract_subclass(&args[0], o, 0).map(V::bool);
            }
            let actual = self.type_of(&args[0])?;
            if self.subtype(&actual, o) {
                return Ok(V::TRUE);
            }
            return Ok(V::bool(
                self.get_optional(&args[0], "__class__")?
                    .is_some_and(|apparent| self.subtype(&apparent, o)),
            ));
        }
        if matches!(n, "__abc_registry_clear" | "__abc_caches_clear") {
            arity(n, args, 0, 0)?;
            no_kw(n, kw)?;
            // Subclass checks are uncached. Only the registry owns entries.
            if n == "__abc_registry_clear" {
                let count = self.abc_registry.len();
                self.abc_registry.retain(|(parent, _)| {
                    parent
                        .upgrade()
                        .map(V::from_rc)
                        .is_some_and(|p| !p.identical(o))
                });
                if count != self.abc_registry.len() {
                    self.abc_token += 1;
                }
            }
            return ok();
        }
        if n == "__abc_instancecheck" {
            arity(n, args, 1, 1)?;
            no_kw(n, kw)?;
            return self.default_isinstance(&args[0], o).map(V::bool);
        }
        if n == "__abc_subclasscheck" {
            arity(n, args, 1, 1)?;
            no_kw(n, kw)?;
            if args[0].class_name().is_none() {
                return Err(ty("issubclass() arg 1 must be a class"));
            }
            return self.subclass_protocol(&args[0], o).map(V::bool);
        }
        if n == "__abc_register" {
            arity("register", args, 1, 1)?;
            no_kw("register", kw)?;
            return self.abc_register(o, &args[0]);
        }
        if n == "__annotate__" {
            arity(n, args, 1, 1)?;
            no_kw(n, kw)?;
            if !matches!(args[0].as_i64()?, 1 | 2) {
                return Err(err("NotImplementedError", ""));
            }
            return self.resolve_annotations(&o.copy_namespace()?);
        }
        if let Some(method) = n.strip_prefix("base:") {
            return self.native_base_call(o, method, args, kw);
        }
        if n == "__get__"
            && let Some(Obj::Native(symbol)) = o.obj()
            && symbol.starts_with('@')
        {
            no_kw(n, kw)?;
            arity(n, args, 1, 2)?;
            if args[0].is_none() {
                if args.get(1).is_none_or(V::is_none) {
                    return Err(ty("__get__(None, None) is invalid"));
                }
                return Ok(o.clone());
            }
            if let Some(kind) = symbol
                .strip_prefix("@base:")
                .and_then(|s| s.split_once(':'))
                .map(|(kind, _)| kind)
                && let Some(cls) = self.classes.get(kind)
                && !self.subtype(&self.type_of(&args[0])?, cls)
            {
                return Err(ty(format!(
                    "descriptor requires a '{kind}' object but received a '{}'",
                    args[0].type_name()
                )));
            }
            return Ok(V::bound(o.clone(), args[0].clone()));
        }
        if matches!(o.storage().obj(), Some(Obj::Property(_))) && self.type_method("property", n) {
            return self.property_call(o, n, args, kw);
        }
        if n == "__get__"
            && matches!(
                o.storage().obj(),
                Some(
                    Obj::ClassMethod(..)
                        | Obj::Static(..)
                        | Obj::Function(_)
                        | Obj::Partial(..)
                        | Obj::Bound(..)
                )
            )
        {
            arity(n, args, 1, 2)?;
            if args[0].is_none() && args.get(1).is_none_or(V::is_none) {
                return Err(ty("__get__(None, None) is invalid"));
            }
            let cls = if let Some(c) = args.get(1).filter(|c| !c.is_none()) {
                c.clone()
            } else {
                self.type_of(&args[0])?
            };
            return self.descriptor(o.clone(), &args[0], &cls);
        }
        if n == "__dir__" {
            arity(n, args, 0, 0)?;
            no_kw(n, kw)?;
            return self.default_dir(Some(o), &o.attrs().unwrap_or_else(V::dict), false);
        }
        if matches!(n, "__reduce__" | "__reduce_ex__" | "__getstate__") {
            return self.reduction(o, n, args, kw);
        }
        if matches!(n, "__typing_subst__" | "__typing_prepare_subst__") {
            return self.prepare_parameter(o, n, args, kw);
        }
        if n == "has_default" {
            arity(n, args, 0, 0)?;
            no_kw(n, kw)?;
            return Ok(V::bool(
                o.attrs()
                    .and_then(|a| a.attr("__default__"))
                    .is_some_and(|v| !v.identical(&self.no_default)),
            ));
        }
        if n == "__call__" {
            return self.call(o, args, kw);
        }
        if matches!(o.storage().obj(),Some(Obj::File(f)) if matches!(f.kind.as_str(),"BytesIO"|"StringIO"))
        {
            if n == "__init__" {
                return self.memory_init(o, args, kw);
            }
            if n == "__setstate__" {
                return self.memory_setstate(o, args, kw);
            }
        }
        if n == "__setstate__" && matches!(o.obj(), Some(Obj::Partial(_))) {
            return self.partial_setstate(o, args, kw);
        }
        if n == "__setstate__" && matches!(o.obj(), Some(Obj::Iter(_))) {
            return self.iter_setstate(o, args, kw);
        }
        if n == "__length_hint__" {
            arity(n, args, 0, 0)?;
            no_kw(n, kw)?;
            return self.iterator_hint(o.storage());
        }
        if n == "__copy__" && o.type_name() == "_tee" {
            arity(n, args, 0, 0)?;
            no_kw(n, kw)?;
            return self.tee_copy(o);
        }
        if n == "__contains__" && o.set_view() {
            arity(n, args, 1, 1)?;
            no_kw(n, kw)?;
            return self.contains(o, &args[0]).map(V::bool);
        }
        if let Some(data) = o.payload()
            && matches!(data.obj(), Some(Obj::Iter(_)))
        {
            if n == "__next__" {
                return self.next_raw(data);
            }
            if n == "__iter__" {
                return Ok(o.clone());
            }
            if n == "__setstate__" {
                return self.iter_setstate(data, args, kw);
            }
        }
        if n == "__reversed__" && matches!(o.storage().obj(), Some(Obj::View(..))) {
            no_kw(n, kw)?;
            arity(n, args, 0, 0)?;
            return self.reverse_storage(o);
        }
        if n == "__next__" {
            return self.next_raw(o);
        }
        if n == "__iter__" {
            return self.iter(o);
        }
        if matches!(
            n,
            "__eq__" | "__ne__" | "__lt__" | "__gt__" | "__le__" | "__ge__"
        ) {
            no_kw(n, kw)?;
            arity(n, args, 1, 1)?;
            let other = &args[0];
            if n == "__ne__" {
                if let Some(eq) = self.special(o, "__eq__")? {
                    let value = self.call1(&eq, other)?;
                    return if value.identical(&V::NOT_IMPL) {
                        Ok(value)
                    } else {
                        Ok(V::bool(!self.truth(&value)?))
                    };
                }
                if let Some(data) = o.payload() {
                    return self.compare("!=", data, other.storage());
                }
            }
            return Ok(if n == "__eq__" && o.identical(other) {
                V::TRUE
            } else if n == "__ne__" && o.identical(other) {
                V::FALSE
            } else {
                V::NOT_IMPL
            });
        }
        if n == "__format__" {
            no_kw(n, kw)?;
            arity(n, args, 1, 1)?;
            if !args[0].as_str()?.is_empty() {
                return Err(ty(format!(
                    "unsupported format string passed to {}.__format__",
                    o.type_name()
                )));
            }
            return self.text_result(o, "str");
        }
        if n == "__sizeof__" {
            arity(n, args, 0, 0)?;
            no_kw(n, kw)?;
            return Ok(Self::native_size(o));
        }
        if matches!(n, "__str__" | "__hash__" | "__repr__") {
            no_kw(n, kw)?;
            arity(n, args, 0, 0)?;
            if n == "__hash__" {
                if matches!(
                    o.obj(),
                    Some(Obj::Slice(..) | Obj::Range(..) | Obj::Memory(_) | Obj::WeakRef(_))
                ) {
                    return self.hash_value(o).map(V::int);
                }
                return Ok(V::int(mapping::identity_hash(o)));
            }
            if n == "__str__" {
                return self.repr(o).map(V::str);
            }
            let cls = self.type_of(o)?;
            let module = cls
                .attrs()
                .and_then(|ns| ns.attr("__module__"))
                .and_then(|v| v.text().map(str::to_owned));
            let name = self.get_attr(&cls, "__qualname__")?;
            let prefix = module
                .filter(|s| s != "builtins")
                .map(|s| format!("{s}."))
                .unwrap_or_default();
            return Ok(V::str(format!(
                "<{prefix}{} object at 0x{:x}>",
                name.as_str()?,
                o.id()
            )));
        }
        if n == "__getattribute__" {
            arity(n, args, 1, 1)?;
            return self.default_get(o, args[0].as_str()?);
        }
        if matches!(
            n,
            "__setattr__" | "__delattr__" | "__type_setattr__" | "__type_delattr__"
        ) {
            if n.starts_with("__type_") != o.class_name().is_some() {
                return Err(ty(format!(
                    "can't apply this {} to {} object",
                    n,
                    o.type_name()
                )));
            }
            if n.ends_with("delattr__") {
                arity(n, args, 1, 1)?;
                return self.default_delete(o, args[0].as_str()?);
            }
            arity(n, args, 2, 2)?;
            return self.default_set(o, args[0].as_str()?, &args[1]);
        }
        if n == "__init__" {
            if !args.is_empty() || !kw.is_empty() {
                let cls = self.type_of(o)?;
                if self.class_lookup(&cls, "__init__").is_some() {
                    return Err(ty(
                        "object.__init__() takes exactly one argument (the instance to initialize)",
                    ));
                }
                if self.class_lookup(&cls, "__new__").is_none() && o.payload().is_none() {
                    return Err(ty(format!(
                        "{}.__init__() takes exactly one argument (the instance to initialize)",
                        o.type_name()
                    )));
                }
            }
            return ok();
        }
        if n == "__new__" {
            if o.identical(&self.classes["UnionType"]) {
                return Err(ty("cannot create 'typing.Union' instances"));
            }
            if !args.is_empty() || !kw.is_empty() {
                if self.class_lookup(o, "__new__").is_some() {
                    return Err(ty(
                        "object.__new__() takes exactly one argument (the type to instantiate)",
                    ));
                }
                if self.class_lookup(o, "__init__").is_none() {
                    return Err(ty(format!(
                        "{}() takes no arguments",
                        o.class_name().unwrap_or("object")
                    )));
                }
            }
            return self.allocate_instance(o);
        }
        if n == "__subclasshook__" {
            arity(n, args, 1, 1)?;
            no_kw(n, kw)?;
            return Ok(V::NOT_IMPL);
        }
        if n == "__init_subclass__" {
            arity(n, args, 0, 0)?;
            no_kw(n, kw)?;
            return ok();
        }
        if n == "__type_new__" {
            return self.type_new(o, args, kw);
        }
        if n == "__type_call__" {
            return self.call_class(o, args, kw);
        }
        if n == "__type_repr__" {
            arity("type.__repr__", args, 0, 0)?;
            no_kw("type.__repr__", kw)?;
            return Self::class_repr(o).map(V::str);
        }
        if n == "__type_init__" {
            arity("type.__init__", args, 3, 3)?;
            return ok();
        }
        if n == "__prepare__" {
            arity(n, args, 2, 2)?;
            return Ok(V::dict());
        }
        match o.obj() {
            Some(Obj::Memory(m)) => m.method(self, o, n, args, kw),
            Some(Obj::Member(..)) => match n {
                "__get__" => {
                    arity(n, args, 1, 2)?;
                    if args[0].is_none() {
                        Ok(o.clone())
                    } else {
                        self.get_member(o, &args[0])
                    }
                }
                "__set__" => {
                    arity(n, args, 2, 2)?;
                    self.set_member(o, &args[0], Some(&args[1]))
                }
                "__delete__" => {
                    arity(n, args, 1, 1)?;
                    self.set_member(o, &args[0], None)
                }
                _ => Err(attr_error(o, n)),
            },
            Some(Obj::List(_) | Obj::Tuple(_) | Obj::Range(..)) => {
                self.sequence_method(o, n, args, kw)
            }
            Some(Obj::Dict(..)) => self.dict_method(o, n, args, kw),
            Some(Obj::View(_, View::Keys | View::Items, _) | Obj::Set(..)) if n == "isdisjoint" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let it = self.iter(&args[0])?;
                while let Some(item) = self.next(&it)? {
                    if self.contains(o, &item)? {
                        return Ok(V::FALSE);
                    }
                }
                Ok(V::TRUE)
            }
            Some(Obj::Set(..)) => self.set_method(o, n, args, kw),
            Some(Obj::Str(s)) => self.text_method(s, n, args, kw),
            Some(Obj::Bytes(_) | Obj::ByteArray(_)) => self.bytes_method(o, n, args, kw),
            Some(Obj::Slice(a, b, c)) if n == "indices" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let len = self.index_integer(&args[0])?;
                let (i, j, s) = self.wide_indices(a, b, c, len)?;
                Ok(V::tuple(vec![V::big(i), V::big(j), V::big(s)]))
            }
            _ if o.is_num() || matches!(o.obj(), Some(Obj::Complex(..))) => {
                self.number_method(o, n, args, kw)
            }
            Some(Obj::Record { kind, .. }) if kind == "SRE_Scanner" => {
                self.scanner_method(o, n, args, kw)
            }
            Some(Obj::Pattern(..)) => self.pattern_method(o, n, args, kw),
            Some(Obj::Record { kind, .. }) if kind == "frame" && n == "clear" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                self.clear_frame(o)
            }
            Some(Obj::Record { kind, .. }) if kind == "Match" => self.match_method(o, n, args, kw),
            Some(Obj::Random(_)) => self.random_method(o, n, args, kw),
            Some(Obj::Hash(state)) => stdlib::hash::method(state, n, args, kw),
            Some(Obj::File(_)) => self.file_method(o, n, args, kw),
            Some(Obj::Class(_)) if n == "__subclasses__" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                Ok(V::list(gc::classes().into_iter().filter(|v|matches!(v.obj(),Some(Obj::Class(k)) if k.bases.borrow().iter().any(|b|b.identical(o)))).collect()))
            }
            Some(Obj::Class(_)) if n == "mro" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                self.default_mro(o)
            }
            Some(Obj::Future(_)) => self.future_method(o, n, args, kw),
            Some(Obj::Await(_)) => match n {
                "__await__" => Ok(o.clone()),
                "close" => {
                    arity(n, args, 0, 0)?;
                    no_kw(n, kw)?;
                    self.close_await(o)
                }
                "send" => {
                    arity(n, args, 1, 1)?;
                    self.poll_await(o, Ok(args[0].clone()))
                }
                "throw" => {
                    let e = self.throw_argument(n, args)?;
                    self.poll_await(o, Err(e))
                }
                _ => Err(attr_error(o, n)),
            },
            Some(Obj::Generator(g)) if g.asynchronous && n != "__aiter__" => {
                self.async_generator_op(o, n, args)
            }
            Some(Obj::Generator(_)) => match n {
                "send" => {
                    arity(n, args, 1, 1)?;
                    self.resume(o, Ok(args[0].clone()))
                }
                "throw" => {
                    let e = self.throw_argument(n, args)?;
                    self.resume(o, Err(e))
                }
                "close" => {
                    arity(n, args, 0, 0)?;
                    no_kw(n, kw)?;
                    self.close_generator(o)
                }
                "__await__" => Ok(tasks::Await::wrapper(o)),
                "__aiter__" => Ok(o.clone()),
                _ => Err(unsupported(format!("async generator method {n}"))),
            },
            _ => Err(unsupported(format!("method {}.{n}", o.type_name()))),
        }
    }
}
