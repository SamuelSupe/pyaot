//! Object state shared by copy, copyreg and pickle. Constructors in a
//! reduction are normal callable objects from the linked module graph.
use super::*;

impl Vm {
    pub fn partial_setstate(&mut self, x: &V, args: &[V], kw: &Kw) -> Py {
        arity("__setstate__", args, 1, 1)?;
        no_kw("__setstate__", kw)?;
        let invalid = || ty("invalid partial state");
        let Some(Obj::Partial(state)) = x.storage().obj() else {
            return Err(invalid());
        };
        let Some(Obj::Tuple(items)) = args[0].storage().obj() else {
            return Err(invalid());
        };
        let [fun, arguments, keywords, attrs] = items.as_slice() else {
            return Err(invalid());
        };
        let Some(Obj::Tuple(values)) = arguments.storage().obj() else {
            return Err(invalid());
        };
        if !self.is_callable(fun)?
            || ![keywords, attrs]
                .iter()
                .all(|v| v.is_none() || v.storage().is_dict())
        {
            return Err(invalid());
        }
        if values
            .last()
            .is_some_and(|v| v.identical(&self.placeholder))
        {
            return Err(ty("trailing Placeholders are not allowed"));
        }
        let dict = |v: &V| {
            if v.is_none() {
                V::dict()
            } else {
                v.storage().clone()
            }
        };
        let fields = dict(attrs);
        if let Some(Obj::Instance { attrs, .. }) = x.obj() {
            attrs.replace(fields.clone());
        }
        state.replace(value::PartialData {
            func: fun.clone(),
            args: arguments.storage().clone(),
            keywords: dict(keywords),
            attrs: fields,
        });
        ok()
    }
    fn default_state(&mut self, object: &V) -> Py {
        let class = self.type_of(object)?;
        let dict = object
            .attrs()
            .filter(|x| object.allows_dict() && x.storage().map().is_ok_and(|m| m.len() != 0))
            .unwrap_or_default();
        let mut values = V::NONE;
        if let Some(names) = class.attrs().and_then(|a| a.attr("__slotnames__"))
            && !names.is_none()
        {
            if !matches!(names.storage().obj(), Some(Obj::List(_))) {
                return Err(ty("__slotnames__ should be a list or None"));
            }
            // Lookup can run __getattr__ and mutate the cached list.
            for name in self.collect_iter(&names)? {
                let key = name.as_str()?;
                if let Some(value) = self.get_optional(object, key)? {
                    if values.is_none() {
                        values = V::dict()
                    }
                    values.put(key, value);
                }
            }
        } else if let Some(Obj::Class(c)) = class.obj()
            && c.slots != 0
        {
            let bases = c.mro.borrow().clone();
            for b in std::iter::once(&class).chain(bases.iter()) {
                let Some(Obj::Class(info)) = b.obj() else {
                    continue;
                };
                for key in &info.slot_names {
                    if let Some(value) = self.get_optional(object, key)? {
                        if values.is_none() {
                            values = V::dict()
                        }
                        values.put(key, value);
                    }
                }
            }
        }
        if values.is_none() {
            Ok(dict)
        } else {
            Ok(V::tuple(vec![dict, values]))
        }
    }
    pub fn reduction(&mut self, x: &V, name: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(name, kw)?;
        let count = usize::from(name == "__reduce_ex__");
        arity(name, args, count, count)?;
        let memory = matches!(x.storage().obj(),Some(Obj::File(f)) if matches!(f.kind.as_str(),"BytesIO"|"StringIO"));
        if name == "__getstate__" {
            return if memory {
                self.memory_getstate(x)
            } else {
                self.default_state(x)
            };
        }
        if let Some(Obj::Record { kind, attrs }) = x.obj()
            && matches!(kind.as_str(), "Template" | "Interpolation")
        {
            let args = if kind == "Template" {
                x.template_parts()?
            } else {
                ["value", "expression", "conversion", "format_spec"]
                    .iter()
                    .map(|k| attrs.attr(k).unwrap_or_default())
                    .collect()
            };
            return Ok(V::tuple(vec![self.type_of(x)?, V::tuple(args)]));
        }
        if x.identical(&V::ellipsis()) {
            return Ok(V::str("Ellipsis"));
        }
        if x.identical(&V::NOT_IMPL) {
            return Ok(V::str("NotImplemented"));
        }
        let proto = if count == 0 { 0 } else { self.index(&args[0])? };
        if count != 0
            && let Some(reduce) = self.special(x, "__reduce__")?
        {
            // A class with a custom reducer may install a per-object override.
            let actual = if x.is_user() {
                self.get_attr(x, "__reduce__")?
            } else {
                reduce
            };
            return self.call0(&actual);
        }
        let class = self.type_of(x)?;
        let data = x.storage();
        if memory {
            if proto < 2 {
                return Err(ty(format!("cannot pickle '{}' object", x.type_name())));
            }
            let state = if let Some(custom) = self.special(x, "__getstate__")? {
                self.call0(&custom)?
            } else {
                self.memory_getstate(x)?
            };
            let registry = self.import("copyreg")?;
            let newobj = self.get_attr(&registry, "__newobj__")?;
            return Ok(V::tuple(vec![
                newobj,
                V::tuple(vec![class]),
                state,
                V::NONE,
                V::NONE,
            ]));
        }
        if let Some(fields) = x.namespace() {
            return Ok(V::tuple(vec![class, V::tuple(vec![]), fields.clone()]));
        }
        if let Some(e) = x.fault() {
            return self.reduce_exception(x, class, e);
        }
        match data.obj() {
            Some(Obj::Partial(state)) => {
                let p = state.borrow().clone();
                let dict = if p.attrs.map()?.len() == 0 {
                    V::NONE
                } else {
                    p.attrs
                };
                return Ok(V::tuple(vec![
                    class,
                    V::tuple(vec![p.func.clone()]),
                    V::tuple(vec![p.func, p.args, p.keywords, dict]),
                ]));
            }
            Some(Obj::Record { kind, attrs })
                if matches!(
                    kind.as_str(),
                    "TypeVar" | "TypeVarTuple" | "ParamSpec" | "_SpecialForm" | "NewType"
                ) =>
            {
                return attrs
                    .attr("__name__")
                    .ok_or_else(|| ty("unnamed type parameter"));
            }
            Some(Obj::Record { kind, attrs }) if kind == "TypeAliasType" => {
                return attrs
                    .attr("__name__")
                    .ok_or_else(|| ty("unnamed type alias"));
            }
            Some(Obj::Record { kind, attrs }) if kind == "GenericAlias" => {
                let origin = attrs
                    .attr("__origin__")
                    .ok_or_else(|| ty("missing generic origin"))?;
                let params = attrs
                    .attr("__args__")
                    .ok_or_else(|| ty("missing generic parameters"))?;
                if attrs
                    .attr("__unpacked__")
                    .is_some_and(|v| v.identical(&V::TRUE))
                {
                    let packed = self.generic_alias(&origin, &params)?;
                    return Ok(V::tuple(vec![
                        self.builtin("next")?,
                        V::tuple(vec![self.iter(&packed)?]),
                    ]));
                }
                return Ok(V::tuple(vec![class, V::tuple(vec![origin, params])]));
            }
            Some(Obj::Record { kind, attrs }) if kind == "sentinel" => {
                return Ok(attrs.attr("__name__").unwrap_or_default());
            }
            Some(Obj::Sentinel(n)) if n == "typing.NoDefault" => return Ok(V::str("NoDefault")),
            Some(Obj::Sentinel(n)) if n == "Placeholder" => return Ok(V::str(n)),
            Some(Obj::Static(..) | Obj::ClassMethod(..)) => {
                return Err(ty(format!("cannot pickle '{}' object", x.type_name())));
            }
            Some(Obj::Native(n))
                if let Some((kind, name)) = native::slot_owner(n)
                    && let Some(base) = self.classes.get(kind).cloned() =>
            {
                return Ok(V::tuple(vec![
                    self.resolve_builtin("getattr")?,
                    V::tuple(vec![base, V::str(name)]),
                ]));
            }
            Some(Obj::Native(n)) if !n.starts_with('@') => return self.get_attr(x, "__qualname__"),
            Some(Obj::Iter(cell)) => return self.reduce_iterator(cell, &class),
            Some(Obj::Range(range)) => {
                let [a, b, c] = range.as_ref();
                return Ok(V::tuple(vec![
                    class,
                    V::tuple([a, b, c].map(|n| V::big(n.clone())).to_vec()),
                ]));
            }
            Some(Obj::Slice(a, b, c)) => {
                return Ok(V::tuple(vec![
                    class,
                    V::tuple(vec![a.clone(), b.clone(), c.clone()]),
                ]));
            }
            Some(Obj::Bound(f, owner)) => {
                let mut n = self.get_attr(f, "__name__")?;
                let key = n.as_str()?;
                if key.starts_with("__") && !key.ends_with("__") {
                    // Private methods keep the original __name__. Find the
                    // declaring class even when the method was inherited.
                    let ty = if owner.class_name().is_some() {
                        owner.clone()
                    } else {
                        self.type_of(owner)?
                    };
                    if let Some(Obj::Class(c)) = ty.obj() {
                        for base in std::iter::once(&ty).chain(c.mro.borrow().iter()) {
                            let mangled = abi::mangle(base.class_name().unwrap_or_default(), key);
                            let Some(d) = base.attrs().and_then(|a| a.attr(&mangled)) else {
                                continue;
                            };
                            let target = match d.obj() {
                                Some(Obj::ClassMethod(inner, _)) => inner,
                                _ => &d,
                            };
                            if target.identical(f) {
                                n = V::str(&mangled);
                                break;
                            }
                        }
                    }
                }
                return Ok(V::tuple(vec![
                    self.resolve_builtin("getattr")?,
                    V::tuple(vec![owner.clone(), n]),
                ]));
            }
            Some(
                Obj::Tls(_)
                | Obj::Hash(_)
                | Obj::Sql(_)
                | Obj::Xml(_)
                | Obj::Packed(_)
                | Obj::ZStream(_)
                | Obj::BufferExport { .. }
                | Obj::Queue(_)
                | Obj::Semaphore(_)
                | Obj::Mapped(_)
                | Obj::Random(_)
                | Obj::View(..)
                | Obj::File(_)
                | Obj::Generator(_)
                | Obj::Await(_)
                | Obj::FrameLocals(_)
                | Obj::Module { .. }
                | Obj::WeakRef(_)
                | Obj::Future(_)
                | Obj::Memory(_)
                | Obj::Function(_),
            ) => return Err(ty(format!("cannot pickle '{}' object", x.type_name()))),
            _ => {}
        }
        let bytearray = matches!(data.obj(), Some(Obj::ByteArray(_)));
        if proto < 2 && x.is_user() && !data.is_set() && !bytearray {
            // Legacy protocols must copy the base value before traversal:
            // the payload can be reached again through a recursive element.
            let registry = self.import("copyreg")?;
            let reducer = self.get_attr(&registry, "_reduce_ex")?;
            return self.call(&reducer, &[x.clone(), V::int(proto)], &Kw::new());
        }
        let custom = self.special(x, "__getstate__")?;
        let state = if let Some(hook) = custom {
            self.call0(&hook)?
        } else {
            if proto < 2
                && !data.is_set()
                && !bytearray
                && !(data.frozen() && data.is_dict())
                && matches!(class.obj(),Some(Obj::Class(c)) if c.slots>0)
            {
                return Err(ty(
                    "a class that defines __slots__ without defining __getstate__ cannot be pickled",
                ));
            }
            self.default_state(x)?
        };
        if data.is_dict() && data.frozen() {
            if proto < 2 {
                return Err(ty("cannot pickle frozendict objects with protocol 0 or 1"));
            }
            return Ok(V::tuple(vec![
                class,
                V::tuple(vec![data.copy_namespace()?]),
                state,
            ]));
        }
        if data.is_set() {
            return Ok(V::tuple(vec![
                class,
                V::tuple(vec![V::list(self.collect_iter(data)?)]),
                state,
            ]));
        }
        if let Some(Obj::ByteArray(b)) = data.obj() {
            let args = if proto < 3 {
                vec![
                    V::str(b.borrow().iter().map(|&v| v as char).collect::<String>()),
                    V::str("latin-1"),
                ]
            } else {
                vec![V::bytes(b.borrow().clone())]
            };
            return Ok(V::tuple(vec![class, V::tuple(args), state]));
        }
        let registry = self.import("copyreg")?;
        if proto < 2 {
            let (base, initial) = if let Some(payload) = x.payload() {
                (self.type_of(payload)?, payload.clone())
            } else if x.is_user() {
                (self.classes["object"].clone(), V::NONE)
            } else {
                return Err(ty(format!("cannot pickle '{}' object", x.type_name())));
            };
            let mut parts = vec![
                self.get_attr(&registry, "_reconstructor")?,
                V::tuple(vec![class, base, initial]),
            ];
            if self.truth(&state)? {
                parts.push(state)
            }
            return Ok(V::tuple(parts));
        }
        let (pos, keywords) = if let Some(ex) = self.special(x, "__getnewargs_ex__")? {
            let result = self.call0(&ex)?;
            let Some(Obj::Tuple(parts)) = result.obj() else {
                return Err(ty("__getnewargs_ex__ should return a tuple"));
            };
            if parts.len() != 2 || !parts[1].is_dict() {
                return Err(ty(
                    "__getnewargs_ex__ should return a pair of (args, kwargs)",
                ));
            }
            (parts[0].clone(), Some(parts[1].clone()))
        } else if let Some(get) = self.special(x, "__getnewargs__")? {
            (self.call0(&get)?, None)
        } else if data.is_num()
            || matches!(
                data.obj(),
                Some(Obj::Str(_) | Obj::Tuple(_) | Obj::Bytes(_) | Obj::Complex(..))
            )
        {
            (V::tuple(vec![data.clone()]), None)
        } else {
            (V::tuple(vec![]), None)
        };
        let Some(Obj::Tuple(argv)) = pos.obj() else {
            return Err(ty("__getnewargs__ should return a tuple"));
        };
        let (helper, args) =
            if let Some(kwargs) = keywords.filter(|d| d.map().is_ok_and(|m| m.len() > 0)) {
                ("__newobj_ex__", vec![class, pos, kwargs])
            } else {
                let mut args = vec![class];
                args.extend_from_slice(argv);
                ("__newobj__", args)
            };
        let list = if matches!(data.obj(), Some(Obj::List(_))) {
            self.iter(x)?
        } else {
            V::NONE
        };
        let dict = if data.is_dict() {
            let items = self.call_method(x, "items", &[])?;
            self.iter(&items)?
        } else {
            V::NONE
        };
        Ok(V::tuple(vec![
            self.get_attr(&registry, helper)?,
            V::tuple(args),
            state,
            list,
            dict,
        ]))
    }
}
