use super::*;
pub(crate) mod mmap;
mod net;
mod os;
mod process;
pub(crate) use process::ProcessLineage;
pub(crate) mod semaphore;
mod shared_memory;
mod spawn;
pub(crate) use net::IoWorkers;
mod binascii;
mod bisect;
mod clock;
mod cmath;
pub(crate) mod compress;
pub(crate) mod deflate;
mod errno;
pub(crate) mod hash;
mod heapq;
mod json;
mod lex;
pub(crate) mod locale;
mod marshal;
mod math;
mod operator;
pub(crate) mod random;
pub(crate) mod re;
mod resource;
mod select;
mod simplequeue;
pub(crate) mod sqlite;
mod stat;
mod statistics;
mod structure;
mod support;
mod syntax;
pub(crate) mod syslog;
mod system;
pub(crate) mod tls;
mod typing;
mod unicode;
pub(crate) mod uuid;
pub(crate) mod xml;
fn export(ns: &V, module: &str, names: &str) {
    for name in names.split_ascii_whitespace() {
        ns.put(name, V::native(format!("{module}.{name}")));
    }
}
impl Vm {
    pub fn init_module(&mut self, n: &str, attrs: &V) -> Py {
        match n {
            "builtins" => {}
            "_native_warnings" => attrs.put("warn", V::native("_native_warnings.warn")),
            "_stat" => stat::init(attrs),
            "_uuid" => uuid::init(self, attrs),
            "syslog" => syslog::init(attrs),
            "_posixshmem" => export(attrs, n, "shm_open shm_unlink"),
            "_process_sem" => export(
                attrs,
                n,
                "create reopen unlink value acquire release timeout",
            ),
            "_mmap" => mmap::init(attrs),
            "_sqlite_native" => sqlite::init(attrs),
            "_xml_native" => export(
                attrs,
                n,
                "create parse error base defer param child foreign entity_limit entity_factor alloc_limit alloc_factor",
            ),
            "_net" => net::init(attrs),
            "_statistics" => export(attrs, n, "_normal_dist_inv_cdf"),
            "_tls" => tls::init(attrs),
            "_posixsubprocess" => export(attrs, n, "fork_exec spawn_native _child_exit_fd"),
            "_select" => export(
                attrs,
                n,
                "_poll poll select epoll_create epoll_ctl epoll_wait",
            ),
            "_inspect" => export(
                attrs,
                n,
                "getattr_static _descriptor_get _references _edges",
            ),
            "_string" => export(attrs, n, "formatter_parser formatter_field_name_split"),
            "string.templatelib" => {
                for name in ["Template", "Interpolation"] {
                    attrs.put(name, self.classes[name].clone());
                }
                export(attrs, n, "convert _template_unpickle");
            }
            "_sre" => self.init_sre(attrs),
            "_random" => {
                let cls = &self.classes["Random"];
                cls.attrs().unwrap().put("__module__", V::str(n));
                attrs.put("Random", cls.clone());
            }
            "atexit" => export(
                attrs,
                n,
                "register unregister _clear _run_exitfuncs _ncallbacks",
            ),
            "_struct" => {
                attrs.put("error", self.classes["error"].clone());
                export(attrs, n, "calcsize pack pack_into unpack unpack_from");
            }
            "_native_context" => export(attrs, n, "current swap"),
            "_functools" => {
                let partial = self.classes["partial"].clone();
                partial
                    .attrs()
                    .unwrap()
                    .put("__module__", V::str("functools"));
                let placeholder_cls = self.classes["_PlaceholderType"].clone();
                placeholder_cls
                    .attrs()
                    .unwrap()
                    .put("__module__", V::str("functools"));
                attrs.put("_PlaceholderType", placeholder_cls);
                let key_type = self.classes["KeyWrapper"].attrs().unwrap();
                key_type.put("__module__", V::str("functools"));
                key_type.put("__hash__", V::NONE);
                attrs.put("partial", partial);
                attrs.put("Placeholder", self.placeholder.clone());
                export(attrs, n, "reduce cmp_to_key");
            }
            "_itertools" => {
                export(attrs, n, "tee");
                for &kind in iter::TOOL_TYPES {
                    attrs.put(kind, self.classes[kind].clone())
                }
            }
            "_array" => export(attrs, n, "pack unpack address"),
            "_annotationlib" => export(attrs, n, "annotation_text expressions class_annotations"),
            "_typing" => return self.init_types("typing", attrs),
            "collections.abc" | "abc" | "_types" => return self.init_types(n, attrs),
            "math" => {
                math::init(attrs);
                let integer = self.import("_math_integer")?;
                for name in math::INTEGER.split_ascii_whitespace() {
                    attrs.put(name, self.get_attr(&integer, name)?);
                }
                attrs.put("integer", integer.clone());
                self.modules.put("math.integer", integer);
            }
            "math.integer" | "_math_integer" => {
                attrs.put("__name__", V::str("math.integer"));
                export(attrs, "math.integer", math::INTEGER)
            }
            "_locale" => return locale::init(self, attrs),
            "marshal" => {
                export(attrs, n, "dump dumps load loads");
                attrs.put("version", V::int(marshal::VERSION as i64));
            }
            "cmath" => cmath::init(attrs),
            "unicodedata" => unicode::init(self, attrs),
            "_pack" => export(
                attrs,
                n,
                "bzip xz zstd run check encode_filter decode_filter dict_id frame frame_size bounds pledge dictionary version",
            ),
            "_zlib" => export(
                attrs,
                n,
                "create copy run adler32 crc32 adler32_combine crc32_combine",
            ),
            "binascii" => binascii::init(self, attrs),
            "_native_hashlib" => hash::init(self, attrs)?,
            "_resource" => resource::init(attrs),
            "faulthandler" => export(
                attrs,
                n,
                "enable disable is_enabled dump_traceback dump_c_stack dump_traceback_later cancel_dump_traceback_later register unregister",
            ),
            "_tracemalloc" => export(
                attrs,
                n,
                "start stop is_tracing get_traceback_limit get_traced_memory get_tracemalloc_memory reset_peak clear_traces _get_object_traceback _get_traces",
            ),
            "_syntax" => export(attrs, n, "parse"),
            "_lex" => export(attrs, n, "tokens"),
            "_heapq" => export(
                attrs,
                n,
                "heapify heappop heappush heappushpop heapreplace heapify_max heappop_max heappush_max heappushpop_max heapreplace_max",
            ),
            "_bisect" => export(
                attrs,
                n,
                "bisect_left bisect_right insort_left insort_right",
            ),
            "_operator" => operator::init(attrs),
            "_json_native" => export(attrs, n, "scan encode quote scanstring"),
            "posix" => return self.init_posix(attrs),
            "os.path" => return self.import("posixpath"),
            "_asyncio" => {
                self.classes["Future"]
                    .attrs()
                    .unwrap()
                    .put("_asyncio_future_blocking", V::FALSE);
                export(
                    attrs,
                    "asyncio",
                    "_set_running_loop _get_running_loop _register_task _register_eager_task _unregister_task _unregister_eager_task _enter_task _leave_task _swap_current_task create_task ensure_future current_task all_tasks get_running_loop get_event_loop isfuture iscoroutine future_add_to_awaited_by future_discard_from_awaited_by",
                );
                for key in [
                    "CancelledError",
                    "InvalidStateError",
                    "TimeoutError",
                    "Future",
                    "Task",
                ] {
                    attrs.put(key, self.classes[key].clone());
                }
            }
            "_clock" => clock::init(attrs),
            "_signal" => self.init_signal_module(attrs)?,
            "sys" => {
                self.init_monitoring(attrs);
                attrs.put("argv", V::list(self.argv.iter().map(V::str).collect()));
                let names = V::set(true);
                for name in include_str!("stdlib315.txt").lines() {
                    self.put_item(&names, &V::str(name), &V::NONE)?;
                }
                attrs.put("stdlib_module_names", names);
                attrs.put("lazy_modules", self.lazy_modules.clone());
                attrs.put("modules", self.modules.clone());
                attrs.put("platform", V::str("linux"));
                for (key, value) in [
                    ("stdin", &self.stdin),
                    ("stdout", &self.stdout),
                    ("stderr", &self.stderr),
                ] {
                    attrs.put(key, value.clone());
                    attrs.put(&format!("__{key}__"), value.clone());
                }
                attrs.put("path_importer_cache", V::dict());
                attrs.put("path_hooks", V::list(vec![]));
                attrs.put("meta_path", V::list(vec![]));
                let prefix = V::str(self.base.to_string_lossy());
                for name in ["prefix", "base_prefix", "exec_prefix", "base_exec_prefix"] {
                    attrs.put(name, prefix.clone());
                }
                attrs.put("_path0", prefix.clone());
                attrs.put(
                    "_stdlib_dir",
                    V::str(self.base.join("<stdlib>").to_string_lossy()),
                );
                attrs.put("path", V::list(vec![prefix]));
                attrs.put("orig_argv", V::list(self.argv.iter().map(V::str).collect()));
                attrs.put("_framework", V::str(""));
                attrs.put("platlibdir", V::str("lib"));
                attrs.put("abiflags", V::str(""));
                attrs.put("float_repr_style", V::str("short"));
                let abi = V::dict();
                abi.put("pointer_bits", V::int(64));
                abi.put("free_threaded", V::FALSE);
                abi.put("debug", V::FALSE);
                abi.put("byteorder", V::str("little"));
                attrs.put(
                    "abi_info",
                    V::new(Obj::Record {
                        kind: "SimpleNamespace".into(),
                        attrs: abi,
                    }),
                );
                attrs.put("maxunicode", V::int(0x10ffff));
                attrs.put("maxsize", V::int(i64::MAX));
                attrs.put("byteorder", V::str("little"));
                attrs.put("version", V::str("3.15.3 (pyaot native)"));
                attrs.put(
                    "_git",
                    V::tuple(vec![V::str("PyAOT"), V::str(""), V::str("")]),
                );
                let version = self.system_info(attrs)?;
                attrs.put("hexversion", V::int(0x030f03f0));
                let options = std::env::var("PYTHONWARNINGS").unwrap_or_default();
                attrs.put(
                    "warnoptions",
                    V::list(
                        options
                            .split(',')
                            .filter(|s| !s.is_empty())
                            .map(V::str)
                            .collect(),
                    ),
                );
                attrs.put("dont_write_bytecode", V::TRUE);
                attrs.put("api_version", V::int(0));
                attrs.put("copyright", V::str("pyaot native Rust runtime"));
                let imp = V::dict();
                imp.put("name", V::str("pyaot"));
                imp.put("version", version);
                imp.put("cache_tag", V::NONE);
                imp.put(
                    "_multiarch",
                    V::str(format!("{}-linux-gnu", std::env::consts::ARCH)),
                );
                imp.put("hexversion", V::int(0x030f03f0));
                imp.put("supports_isolated_interpreters", V::FALSE);
                attrs.put(
                    "implementation",
                    V::new(Obj::Record {
                        kind: "SimpleNamespace".into(),
                        attrs: imp,
                    }),
                );
                attrs.put(
                    "builtin_module_names",
                    V::tuple(abi::MODULES.iter().map(V::str).collect()),
                );
                attrs.put("_xoptions", V::dict());
                attrs.put(
                    "executable",
                    V::str(self.argv.first().map_or("", String::as_str)),
                );
                let hook = V::native("sys.breakpointhook");
                attrs.put("breakpointhook", hook.clone());
                attrs.put("__breakpointhook__", hook);
                attrs.put("__unraisablehook__", V::native("sys.unraisablehook"));
                let hook = V::native("sys.displayhook");
                attrs.put("displayhook", hook.clone());
                attrs.put("__displayhook__", hook);
                let hook = V::native("sys.excepthook");
                attrs.put("excepthook", hook.clone());
                attrs.put("__excepthook__", hook);
                export(
                    attrs,
                    n,
                    "is_finalizing is_remote_debug_enabled _is_gil_enabled getswitchinterval setswitchinterval _is_interned get_asyncgen_hooks set_asyncgen_hooks get_coroutine_origin_tracking_depth set_coroutine_origin_tracking_depth unraisablehook gettrace settrace getprofile setprofile call_tracing get_lazy_imports set_lazy_imports get_lazy_imports_filter set_lazy_imports_filter intern exit audit addaudithook getrefcount getsizeof _getframe _getframemodulename getdefaultencoding getfilesystemencoding getfilesystemencodeerrors getrecursionlimit setrecursionlimit exception exc_info set_int_max_str_digits get_int_max_str_digits",
                );
            }
            "errno" => errno::init(self, attrs)?,
            "_queue" => {
                for name in ["SimpleQueue", "Empty"] {
                    attrs.put(name, self.classes[name].clone())
                }
            }
            "_native_io" => {
                export(
                    attrs,
                    n,
                    "_canonical _partial_multibyte _raw_codec _multibyte _is_resource",
                );
                attrs.put("_codec_functions", self.codec_primitives());
                attrs.put("DEFAULT_BUFFER_SIZE", V::int(131072));
                for name in [
                    "_IOBase",
                    "_RawIOBase",
                    "_BufferedIOBase",
                    "_TextIOBase",
                    "FileIO",
                    "StringIO",
                    "BytesIO",
                    "TextIOWrapper",
                    "BufferedReader",
                    "BufferedWriter",
                    "BufferedRandom",
                    "UnsupportedOperation",
                ] {
                    self.classes[name].attrs().unwrap().put(
                        "__module__",
                        V::str(if name == "UnsupportedOperation" {
                            "io"
                        } else {
                            "_io"
                        }),
                    );
                    attrs.put(name, self.classes[name].clone());
                }
                attrs.put("open", self.builtin("open")?);
                for (key, offset) in [("SEEK_SET", 0), ("SEEK_CUR", 1), ("SEEK_END", 2)] {
                    attrs.put(key, V::int(offset));
                }
            }
            "gc" => {
                attrs.put("garbage", V::list(vec![]));
                attrs.put("callbacks", V::list(vec![]));
                for (name, value) in [
                    ("STATS", 1),
                    ("COLLECTABLE", 2),
                    ("UNCOLLECTABLE", 4),
                    ("SAVEALL", 32),
                    ("LEAK", 38),
                ] {
                    attrs.put(&format!("DEBUG_{name}"), V::int(value))
                }
                export(
                    attrs,
                    n,
                    "collect get_count get_stats get_objects get_referents get_referrers get_threshold set_threshold get_debug set_debug freeze unfreeze get_freeze_count is_finalized is_tracked isenabled disable enable",
                );
            }
            "_weakref" => {
                let cls = self.classes["ReferenceType"].clone();
                cls.attrs().unwrap().put("__module__", V::str("weakref"));
                attrs.put("ref", cls.clone());
                attrs.put("ReferenceType", cls);
                for name in ["ProxyType", "CallableProxyType"] {
                    let cls = self.classes[name].clone();
                    cls.attrs().unwrap().put("__module__", V::str("weakref"));
                    attrs.put(name, cls);
                }
                export(
                    attrs,
                    n,
                    "proxy getweakrefs getweakrefcount _remove_dead_weakref",
                );
            }
            "_native_importlib" => {
                attrs.put(
                    "_entry_module",
                    self.program.entry_module.as_ref().map_or(V::NONE, V::str),
                );
                export(
                    attrs,
                    "importlib",
                    "import_module invalidate_caches _find_spec _find_spec_file _run_linked _resource_names _resource _module_names",
                )
            }
            _ => {
                return Err(unsupported(format!(
                    "module {n} has no native implementation"
                )));
            }
        }
        ok()
    }
    pub fn standard(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        match n {
            "_posixsubprocess.spawn_native" => spawn::launch(self, args, kw),
            "_posixsubprocess._child_exit_fd" => self.watch_child_exit(args, kw),
            "_native_warnings.warn" => self.issue_warning(args, kw),
            "_uuid.generate_time_safe" => uuid::generate(self, args, kw),
            _ if let Some(key) = n.strip_prefix("syslog.") => syslog::call(self, key, args, kw),
            _ if let Some(key) = n.strip_prefix("_stat.") => stat::call(self, key, args, kw),
            _ if let Some(key) = n.strip_prefix("_posixshmem.") => {
                shared_memory::call(self, key, args, kw)
            }
            _ if let Some(key) = n.strip_prefix("_process_sem.") => {
                semaphore::call(self, key, args, kw)
            }
            _ if let Some(key) = n.strip_prefix("_mmap.") => mmap::call(self, key, args, kw),
            _ if let Some(key) = n.strip_prefix("_sqlite_native.") => {
                sqlite::call(self, key, args, kw)
            }
            _ if let Some(key) = n.strip_prefix("_xml_native.") => xml::call(self, key, args, kw),
            "_statistics._normal_dist_inv_cdf" => statistics::inverse(self, args, kw),
            _ if let Some(key) = n.strip_prefix("_tls.") => tls::call(self, key, args, kw),
            "_types._report_unraisable" => {
                no_kw(n, kw)?;
                arity(n, args, 3, 3)?;
                if args[1].fault().is_none() {
                    return Err(ty("expected an exception"));
                }
                self.unraisable(args[0].as_str()?, &args[1], &args[2]);
                ok()
            }
            "_types._linked_lines" => {
                no_kw(n, kw)?;
                arity(n, args, 1, 1)?;
                let path = args[0].as_str()?;
                let mut lines = std::collections::BTreeSet::new();
                let mut found = false;
                for code in self.program.functions.iter() {
                    if code.file == path || self.base.join(&code.file).to_string_lossy() == path {
                        found = true;
                        lines.extend(code.statements.iter().copied());
                    }
                }
                if found {
                    Ok(V::tuple(
                        lines
                            .into_iter()
                            .map(|line| V::int(i64::from(line)))
                            .collect(),
                    ))
                } else {
                    ok()
                }
            }
            "_types._freeze_type" | "_net._freeze_type" => {
                no_kw("_freeze_type", kw)?;
                arity("_freeze_type", args, 1, 1)?;
                let Some(Obj::Class(c)) = args[0].obj() else {
                    return Err(ty("expected a type"));
                };
                c.immutable.set(true);
                Ok(args[0].clone())
            }
            _ if n.starts_with("_net.") => self.socket_call(&n[5..], args, kw),
            "_posixsubprocess.fork_exec" => self.spawn_child(args, kw),
            "_select._poll" => self.poll_fds(args, kw),
            "_select.poll" => {
                let module = self.import("select")?;
                let new = self.get_attr(&module, "_new_poll")?;
                self.call(&new, args, kw)
            }
            "_select.epoll_create" | "_select.epoll_ctl" | "_select.epoll_wait" => {
                self.epoll_op(n, args, kw)
            }
            "_select.select" => {
                let m = self.import("select")?;
                let f = self.get_attr(&m, "_select")?;
                self.call(&f, args, kw)
            }
            "_annotationlib.class_annotations" => {
                arity(n, args, 1, 1)?;
                self.default_get(&args[0], "__annotations__")
            }
            "_annotationlib.expressions" => {
                arity(n, args, 1, 1)?;
                self.annotation_expressions(&args[0])
            }
            "_annotationlib.annotation_text" => {
                arity(n, args, 1, 1)?;
                self.annotation_text(&args[0])
            }
            "_inspect.getattr_static" => self.static_attr(args, kw),
            "sys.breakpointhook" => self.breakpoint_hook(args, kw),
            _ if let Some(op) = n.strip_prefix("sys.monitoring.") => {
                self.monitoring_op(op, args, kw)
            }
            "sys.gettrace" | "sys.settrace" | "sys.getprofile" | "sys.setprofile"
            | "sys.call_tracing" => self.trace_call(n, args, kw),
            "_inspect._edges" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                self.code_edges(&args[0])
            }
            "_inspect._references" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                self.code_reads(&args[0])
            }
            "_inspect._clear_frame" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                self.clear_frame(&args[0])
            }
            "_inspect._descriptor_get" => {
                arity(n, args, 2, 2)?;
                no_kw(n, kw)?;
                let owner = self.type_of(&args[1])?;
                self.descriptor(args[0].clone(), &args[1], &owner)
            }
            "_string.formatter_parser" | "_string.formatter_field_name_split" => {
                fields::module_call(n, args, kw)
            }
            "_types._ordered_change" => self.ordered_change(args, kw),
            "_types._ordered_view" => {
                arity(n, args, 2, 2)?;
                no_kw(n, kw)?;
                if !args[0].storage().is_dict() {
                    return Err(ty("expected a dictionary"));
                }
                let kind = match args[1].as_str()? {
                    "items" => View::Items,
                    "keys" => View::Keys,
                    "values" => View::Values,
                    _ => return Err(value_error("unknown dictionary view")),
                };
                Ok(V::new(Obj::View(args[0].clone(), kind, true)))
            }
            "string.templatelib._template_unpickle" => {
                arity(n, args, 2, 2)?;
                no_kw(n, kw)?;
                let strings = self.collect_iter(&args[0])?;
                let values = self.collect_iter(&args[1])?;
                if strings.len() != values.len() + 1 {
                    return Err(value_error("invalid template string count"));
                }
                let mut parts = vec![strings[0].clone()];
                for (value, text) in values.into_iter().zip(strings.into_iter().skip(1)) {
                    parts.push(value);
                    parts.push(text);
                }
                self.template(&V::tuple(parts))
            }
            "string.templatelib.convert" => self.template_call("convert", args, kw),
            _ if n.starts_with("typing.")
                || n.starts_with("_typing.")
                || n.starts_with("abc.")
                || n.starts_with("types.") =>
            {
                self.typing_call(n, args, kw)
            }
            _ if n.starts_with("atexit.")
                || n.starts_with("_itertools.")
                || n.starts_with("_functools.")
                || n.starts_with("_array.")
                || matches!(
                    n,
                    "str.maketrans"
                        | "dict.fromkeys"
                        | "frozendict.fromkeys"
                        | "memoryview._from_flags"
                        | "bytes.fromhex"
                        | "bytearray.fromhex"
                        | "bytes.maketrans"
                        | "bytearray.maketrans"
                        | "int.from_bytes"
                        | "float.fromhex"
                        | "float.__getformat__"
                        | "float.from_number"
                        | "complex.from_number"
                ) =>
            {
                self.utility_call(n, args, kw)
            }
            _ if n.starts_with("_sre.") => self.sre_call(&n[5..], args, kw),
            _ if n.starts_with("_resource.") => resource::call(self, &n[10..], args, kw),
            _ if let Some(key) = n.strip_prefix("faulthandler.") => self.dump_op(key, args, kw),
            _ if let Some(key) = n.strip_prefix("_tracemalloc.") => {
                allocations::call(self, key, args, kw)
            }
            "_syntax.parse" => syntax::parse(self, args, kw),
            "_lex.tokens" => lex::tokens(args, kw),
            _ if n.starts_with("_heapq.") => heapq::call(self, &n[7..], args, kw),
            _ if n.starts_with("_bisect.") => self.bisect(&n[8..], args, kw),
            "_operator._compare_digest" => hash::compare(args, kw),
            _ if n.starts_with("_operator.") => self.operator(&n[10..], args, kw),
            "_native_io._partial_multibyte" => {
                arity(n, args, 3, 3)?;
                no_kw(n, kw)?;
                let bytes = methods::binary::bytes_data(&args[0])?;
                let codec = codec::canonical(args[1].as_str()?)?;
                let policy = args[2].as_str()?;
                let (s, size) = if matches!(codec, "raw-unicode-escape" | "unicode-escape") {
                    codec::decode_escape(codec, &bytes, policy, false)?
                } else if codec == "utf-7" {
                    codec::decode_utf7(&bytes, policy, false)?
                } else if codec::is_cjk(codec) {
                    codec::decode_cjk(codec, &bytes, policy, false)?
                } else {
                    return Err(value_error("expected a multibyte encoding"));
                };
                Ok(V::tuple(vec![V::str(s), V::int(size as i64)]))
            }
            _ if n.starts_with("_codecs.") => self.codec_primitive(&n[8..], args, kw),
            "_native_io._is_resource" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let path = self.path(&args[0])?;
                Ok(V::bool(
                    self.resource(&path).is_some() || !self.resource_children(&path).is_empty(),
                ))
            }
            "_native_io._multibyte" => self.multibyte_call(args, kw),
            "_native_io._raw_codec" => self.raw_codec(args, kw),
            "_native_io._canonical" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                Ok(V::str(codec::canonical(args[0].as_str()?)?))
            }
            _ if n.starts_with("_pack.") => compress::call(&n[6..], args, kw),
            _ if n.starts_with("_zlib.") => deflate::call(&n[6..], args, kw),
            _ if n.starts_with("binascii.") => self.ascii_call(&n[9..], args, kw),
            _ if let Some(key) = n.strip_prefix("_native_hashlib.") => {
                hash::provider::call(self, key, args, kw)
            }
            "hashlib.pbkdf2_hmac" | "hashlib.scrypt" => hash::derive(self, &n[8..], args, kw),
            _ if n.starts_with("hashlib.") => hash::new(self, &n[8..], args, kw),
            _ if n.starts_with("unicodedata.") => self.unicode_call(&n[12..], args, kw),
            _ if n.starts_with("_locale.") => locale::call(self, &n[8..], args, kw),
            _ if n.starts_with("marshal.") => self.marshal_call(&n[8..], args, kw),
            _ if n.starts_with("cmath.") => self.cmath_call(&n[6..], args, kw),
            _ if let Some(name) = n.strip_prefix("math.integer.") => self.math_call(name, args, kw),
            _ if n.starts_with("math.") => self.math_call(&n[5..], args, kw),
            _ if n.starts_with("_json_native.") => self.json_call(&n[13..], args, kw),
            _ if n.starts_with("os.") => self.os_builtin(n, args, kw),
            _ if n.starts_with("asyncio.") => self.async_builtin(&n[8..], args, kw),
            _ if n.starts_with("_struct.") => self.struct_call(&n[8..], args, kw),
            _ if n.starts_with("_signal.") => self.signal_op(&n[8..], args, kw),
            _ if n.starts_with("_clock.") => self.clock_call(&n[7..], args, kw),
            "_native_context.current" => {
                arity(n, args, 0, 0)?;
                Ok(self.context.clone())
            }
            "_native_context.swap" => {
                arity(n, args, 1, 1)?;
                if !matches!(args[0].obj(), Some(Obj::Dict(_, false))) {
                    return Err(ty("expected a context dictionary"));
                }
                Ok(std::mem::replace(&mut self.context, args[0].clone()))
            }
            "sys.get_lazy_imports" | "sys.get_lazy_imports_filter" => {
                no_kw(n, kw)?;
                arity(n, args, 0, 0)?;
                if n.ends_with("_filter") {
                    Ok(self.lazy_filter.clone())
                } else {
                    Ok(V::str(if self.lazy_all { "all" } else { "normal" }))
                }
            }
            "sys.set_lazy_imports" => {
                no_kw(n, kw)?;
                arity(n, args, 1, 1)?;
                self.lazy_all = match args[0].text() {
                    Some("all") => true,
                    Some("normal") => false,
                    Some(_) => return Err(value_error("mode must be 'normal' or 'all'")),
                    _ => return Err(ty("mode must be a string: 'normal' or 'all'")),
                };
                ok()
            }
            "sys.set_lazy_imports_filter" => {
                no_kw(n, kw)?;
                arity(n, args, 1, 1)?;
                if !args[0].is_none() && !self.is_callable(&args[0])? {
                    return Err(value_error("filter provided but is not callable"));
                }
                self.lazy_filter = args[0].clone();
                ok()
            }
            "sys.getswitchinterval" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                Ok(V::float(self.switch_interval_us as f64 / 1_000_000.0))
            }
            "sys.setswitchinterval" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let seconds = self.real(&args[0])?;
                if seconds <= 0.0 {
                    return Err(value_error("switch interval must be strictly positive"));
                }
                // This is a scheduler preference. In a single-owner program
                // there is no second Python thread to receive a timeslice.
                self.switch_interval_us = (seconds * 1_000_000.0) as u64;
                ok()
            }
            "sys.is_remote_debug_enabled" | "sys._is_gil_enabled" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                Ok(V::FALSE)
            }
            "sys._is_interned" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let text = args[0].as_str()?;
                Ok(V::bool(
                    self.interned
                        .borrow()
                        .get(text)
                        .and_then(std::rc::Weak::upgrade)
                        .is_some_and(|rc| V::from_rc(rc).identical(&args[0])),
                ))
            }
            "sys.intern" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let x = &args[0];
                if !matches!(x.obj(), Some(Obj::Str(_))) {
                    return Err(ty(format!("can't intern {}", x.type_name())));
                }
                Ok(self.intern_text(x.as_str()?, Some(x)))
            }
            "sys.get_int_max_str_digits" => {
                no_kw(n, kw)?;
                arity(n, args, 0, 0)?;
                Ok(V::int(self.max_digits as i64))
            }
            "sys.set_int_max_str_digits" => {
                let [v] = named(n, args, kw, ["maxdigits"], 1)?;
                let limit = i32::try_from(self.index(v.unwrap())?)
                    .map_err(|_| overflow("Python int too large to convert to C int"))?;
                if limit != 0 && limit < 640 {
                    return Err(value_error("maxdigits must be 0 or larger than 640"));
                }
                self.max_digits = limit as usize;
                ok()
            }
            "sys.getrefcount" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                // Reference counts for constants must not depend on whether
                // the stack was inspected between two calls.
                for frame in &self.stack {
                    self.code_object(frame.code);
                }
                Ok(V::int(gc::object_references(&args[0]) as i64))
            }
            "sys.displayhook" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                self.display_value(&args[0])
            }
            "sys.excepthook" => {
                arity(n, args, 3, 3)?;
                no_kw(n, kw)?;
                if args[1].fault().is_none() {
                    let stream = self.sys_stream("stderr", &self.stderr)?;
                    let message = format!(
                        "TypeError: print_exception(): Exception expected for value, {} found\n",
                        args[1].type_name()
                    );
                    self.call_method(&stream, "write", &[V::str(message)])?;
                    return ok();
                }
                if self.program.modules.iter().any(|m| m.name == "traceback") {
                    let traceback = self.import("traceback")?;
                    return self.call_method(&traceback, "print_exception", args);
                }
                self.display_error(&args[1], &mut HashSet::new());
                ok()
            }
            "sys.unraisablehook" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                self.default_unraisable(&args[0])
            }
            "sys.is_finalizing" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                Ok(V::bool(self.finalizing))
            }
            "sys.get_asyncgen_hooks" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                let records = self.import("_osrecords")?;
                let hooks = self.asyncgen_hooks.to_vec();
                self.call_method(&records, "asyncgen_hooks", &[V::tuple(hooks)])
            }
            "sys.set_asyncgen_hooks" => {
                let supplied = named(n, args, kw, ["firstiter", "finalizer"], 0)?;
                let mut hooks = self.asyncgen_hooks.clone();
                for (idx, key) in [(1, "finalizer"), (0, "firstiter")] {
                    if let Some(func) = supplied[idx] {
                        if !func.is_none() && !self.is_callable(func)? {
                            return Err(ty(format!(
                                "callable {key} expected, got {}",
                                func.type_name()
                            )));
                        }
                        hooks[idx] = func.clone();
                    }
                }
                for (idx, event) in [
                    (1, "sys.set_asyncgen_hook_finalizer"),
                    (0, "sys.set_asyncgen_hook_firstiter"),
                ] {
                    if supplied[idx].is_some() {
                        self.audit(event, &[])?;
                    }
                }
                self.asyncgen_hooks = hooks;
                ok()
            }
            "sys.get_coroutine_origin_tracking_depth" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                Ok(V::int(self.origin_depth as i64))
            }
            "sys.set_coroutine_origin_tracking_depth" => {
                let [depth] = named(n, args, kw, ["depth"], 1)?;
                let depth = self.index(depth.unwrap())?;
                if depth < 0 {
                    return Err(value_error("depth must be >= 0"));
                }
                self.origin_depth = depth as usize;
                ok()
            }
            "sys.getsizeof" => self.get_sizeof(args, kw),
            "sys._getframemodulename" => {
                arity(n, args, 0, 1)?;
                no_kw(n, kw)?;
                let depth = args
                    .first()
                    .map(|v| self.index(v))
                    .transpose()?
                    .unwrap_or(0)
                    .max(0) as usize;
                Ok(self
                    .stack
                    .iter()
                    .rev()
                    .nth(depth)
                    .and_then(|f| f.env.as_env().globals.attr("__name__"))
                    .unwrap_or_default())
            }
            "sys._getframe" => {
                arity(n, args, 0, 1)?;
                no_kw(n, kw)?;
                let depth = args
                    .first()
                    .map(|v| self.index(v))
                    .transpose()?
                    .unwrap_or(0);
                self.visible_frame(depth.max(0) as usize)
            }
            "sys.getdefaultencoding" | "sys.getfilesystemencoding" => {
                arity(n, args, 0, 0)?;
                Ok(V::str("utf-8"))
            }
            "sys.getfilesystemencodeerrors" => {
                arity(n, args, 0, 0)?;
                Ok(V::str("surrogateescape"))
            }
            "sys.audit" => {
                arity(n, args, 1, usize::MAX)?;
                no_kw(n, kw)?;
                self.audit(args[0].as_str()?, &args[1..])
            }
            "sys.addaudithook" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                self.audit("sys.addaudithook", &[])?;
                self.audit_hooks.push(args[0].clone());
                ok()
            }
            "sys.exit" => self.builtin_call("exit", args, kw),
            "sys.getrecursionlimit" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                Ok(V::int(self.recursion_limit as i64))
            }
            "sys.setrecursionlimit" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let limit = self.index_integer(&args[0])?.to_i32().ok_or_else(|| {
                    err("OverflowError", "Python int too large to convert to C int")
                })?;
                if limit < 1 {
                    return Err(err(
                        "ValueError",
                        "recursion limit must be greater or equal than 1",
                    ));
                }
                if limit as usize <= self.stack.len() {
                    return Err(err(
                        "RecursionError",
                        format!(
                            "cannot set the recursion limit to {limit} at the recursion depth {}: the limit is too low",
                            self.stack.len()
                        ),
                    ));
                }
                self.recursion_limit = limit as usize;
                ok()
            }
            "sys.exception" => Ok(self.handled.last().cloned().unwrap_or_default()),
            "sys.exc_info" => {
                let ex = self.handled.last().cloned().unwrap_or_default();
                let class = if ex.is_none() {
                    V::NONE
                } else {
                    self.type_of(&ex)?
                };
                Ok(V::tuple(vec![class, ex.clone(), self.traceback(&ex)]))
            }
            "_weakref._remove_dead_weakref" => {
                no_kw(n, kw)?;
                arity(n, args, 2, 2)?;
                self.remove_dead_ref(&args[0], &args[1])
            }
            "_weakref.proxy" => self.make_weakref(args, kw, true),
            "_weakref.getweakrefs" | "_weakref.getweakrefcount" => {
                no_kw(n, kw)?;
                arity(n, args, 1, 1)?;
                let refs = gc::weak::refs(&args[0]);
                Ok(if n.ends_with("count") {
                    V::int(refs.len() as i64)
                } else {
                    V::list(refs)
                })
            }
            "gc.is_finalized" | "gc.is_tracked" => {
                no_kw(n, kw)?;
                arity(n, args, 1, 1)?;
                Ok(V::bool(args[0].obj().is_some_and(|o| {
                    if n.ends_with("finalized") {
                        o.finalized()
                    } else {
                        match o {
                            Obj::Class(c) => !c.builtin,
                            Obj::Instance { class, .. }
                                if class.borrow().identical(&self.classes["object"]) =>
                            {
                                false
                            }
                            Obj::Tuple(t) if t.is_empty() => false,
                            _ => o.tracked(),
                        }
                    }
                })))
            }
            "gc.isenabled" | "gc.enable" | "gc.disable" => {
                no_kw(n, kw)?;
                arity(n, args, 0, 0)?;
                if n == "gc.isenabled" {
                    return Ok(V::bool(gc::automatic()));
                }
                gc::set_automatic(n == "gc.enable");
                ok()
            }
            "gc.get_objects" => {
                let [age] = named(n, args, kw, ["generation"], 0)?;
                let generation = age
                    .filter(|g| !g.is_none())
                    .map(|g| self.index(g))
                    .transpose()?;
                if generation.is_some_and(|g| !(0..=2).contains(&g)) {
                    return Err(value_error("invalid generation"));
                }
                Ok(gc::objects(generation.map(|n| n as u8)))
            }
            "gc.get_referents" | "gc.get_referrers" => {
                no_kw(n, kw)?;
                Ok(if n == "gc.get_referents" {
                    gc::referents(self, args)
                } else {
                    gc::referrers(self, args)
                })
            }
            "gc.collect" => {
                let [generation] = named(n, args, kw, ["generation"], 0)?;
                let generation = generation.map(|g| self.index(g)).transpose()?.unwrap_or(2);
                if !(0..=2).contains(&generation) {
                    return Err(value_error("invalid generation"));
                }
                Ok(V::int(gc::collect_generation(self, generation) as i64))
            }
            "gc.get_threshold" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                Ok(V::tuple(gc::thresholds().map(V::int).to_vec()))
            }
            "gc.set_threshold" => {
                arity(n, args, 1, 3)?;
                no_kw(n, kw)?;
                let mut values = gc::thresholds();
                for (slot, v) in values.iter_mut().zip(args) {
                    *slot = self.index(v)?
                }
                gc::set_threshold(values);
                ok()
            }
            "gc.get_count"
            | "gc.get_stats"
            | "gc.get_debug"
            | "gc.get_freeze_count"
            | "gc.freeze"
            | "gc.unfreeze" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                Ok(match n {
                    "gc.get_count" => V::tuple(gc::counts().map(|n| V::int(n as i64)).to_vec()),
                    "gc.get_stats" => gc::stats(),
                    "gc.get_debug" => V::int(gc::debug()),
                    "gc.get_freeze_count" => V::int(gc::frozen_count() as i64),
                    _ => {
                        gc::freeze(n == "gc.freeze");
                        V::NONE
                    }
                })
            }
            "gc.set_debug" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                gc::set_debug(self.index(&args[0])?);
                ok()
            }
            "importlib._resource_names" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                Ok(V::tuple(
                    self.program.resources.keys().map(V::str).collect(),
                ))
            }
            "importlib._resource" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let name = args[0].as_str()?;
                self.program
                    .resources
                    .get(name)
                    .cloned()
                    .map(V::bytes)
                    .ok_or_else(|| err("FileNotFoundError", name))
            }
            "importlib._module_names" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                Ok(V::tuple(
                    self.program
                        .modules
                        .iter()
                        .map(|m| V::tuple(vec![V::str(&m.name), V::bool(m.package)]))
                        .collect(),
                ))
            }
            "importlib._run_linked" => {
                arity(n, args, 2, 2)?;
                no_kw(n, kw)?;
                self.run_linked_code(&args[0], &args[1])
            }
            "importlib._loader_exec_module" => {
                arity(n, args, 2, 2)?;
                no_kw(n, kw)?;
                self.exec_linked_module(args[0].as_str()?, &args[1])
            }
            "importlib._loader_create_module" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                ok()
            }
            "importlib._loader_get_data" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let path = self.path(&args[0])?;
                if let Some(bytes) = self.resource(&path) {
                    return Ok(V::bytes(bytes.to_vec()));
                }
                Ok(V::bytes(
                    std::fs::read(&path).map_err(|e| descriptors::path_error(e, &path))?,
                ))
            }
            "importlib._loader_get_resource_reader" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let name = args[0].as_str()?;
                let Some(linked) = self.program.modules.iter().find(|m| m.name == name) else {
                    return ok();
                };
                let package = linked.package;
                let common = self.import("importlib.resources._common")?;
                self.call_method(
                    &common,
                    "_CompiledReader",
                    &[args[0].clone(), V::bool(package)],
                )
            }
            _ if n.starts_with("importlib._loader_") => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let name = args[0].as_str()?;
                let module = self.program.modules.iter().find(|m| m.name == name);
                if module.is_none() && !abi::MODULES.contains(&name) {
                    return Err(err("ImportError", format!("No module named '{name}'")));
                }
                match (n, module) {
                    ("importlib._loader_is_package", _) => {
                        Ok(V::bool(module.is_some_and(|m| m.package)))
                    }
                    ("importlib._loader_get_code", Some(m)) if !m.namespace => {
                        Ok(self.code_object(m.entry))
                    }
                    ("importlib._loader_get_filename", Some(m)) if !m.namespace => Ok(V::str(
                        self.base
                            .join(&self.program.functions[m.entry as usize].file)
                            .to_string_lossy(),
                    )),
                    ("importlib._loader_get_source", Some(m)) if !m.namespace => {
                        // Optional adjacent source is for linecache and inspect.
                        // It cannot affect the linked initializer or module set.
                        let path = self
                            .base
                            .join(&self.program.functions[m.entry as usize].file);
                        match std::fs::read_to_string(path) {
                            Ok(text) => Ok(V::str(
                                text.trim_start_matches('\u{feff}')
                                    .replace("\r\n", "\n")
                                    .replace('\r', "\n"),
                            )),
                            Err(_) => ok(),
                        }
                    }
                    _ => ok(),
                }
            }
            "importlib._find_spec_file" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let path = self.path(&args[0])?;
                let linked = self.program.modules.iter().find(|m| {
                    !m.namespace
                        && self
                            .base
                            .join(&self.program.functions[m.entry as usize].file)
                            == path
                });
                Ok(linked.map_or(V::NONE, |m| self.module_spec(&m.name)))
            }
            "importlib._find_spec" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                Ok(self.module_spec(args[0].as_str()?))
            }
            "importlib.invalidate_caches" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                let sys = self.import("sys")?;
                let hooks = self.get_attr(&sys, "meta_path")?;
                for hook in self.collect_iter(&hooks)? {
                    if let Some(invalidate) = self.get_optional(&hook, "invalidate_caches")? {
                        self.call0(&invalidate)?;
                    }
                }
                ok()
            }
            "importlib.import_module" => self.import_module(args, kw),
            _ => Err(unsupported(format!("native function {n}"))),
        }
    }
}
