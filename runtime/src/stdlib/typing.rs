use super::*;
mod aliases;

const ABCS: &str = "Iterable Iterator Generator AsyncIterable AsyncIterator AsyncGenerator Container Collection Sized Callable Sequence MutableSequence Mapping MutableMapping MappingView KeysView ItemsView ValuesView Set MutableSet Hashable Reversible Awaitable Coroutine";
fn record(kind: &str, attrs: V) -> V {
    V::new(Obj::Record {
        kind: kind.into(),
        attrs,
    })
}
impl Vm {
    pub fn init_types(&mut self, n: &str, attrs: &V) -> Py {
        match n {
            "_types" => {
                export(
                    attrs,
                    n,
                    "_ordered_view _ordered_change _freeze_type _report_unraisable _linked_lines",
                );
                for (name, kind) in [
                    ("EllipsisType", "ellipsis"),
                    ("NotImplementedType", "NotImplementedType"),
                    ("BuiltinMethodType", "builtin_function_or_method"),
                    ("WrapperDescriptorType", "wrapper_descriptor"),
                    ("MethodWrapperType", "method-wrapper"),
                    ("MethodDescriptorType", "method_descriptor"),
                    ("ClassMethodDescriptorType", "classmethod_descriptor"),
                    ("LazyImportType", "lazy_import"),
                    ("FrameType", "frame"),
                    ("TracebackType", "traceback"),
                    ("CellType", "cell"),
                    ("CodeType", "code"),
                    ("MappingProxyType", "mappingproxy"),
                    ("MemberDescriptorType", "member_descriptor"),
                    ("GetSetDescriptorType", "getset_descriptor"),
                    ("FrameLocalsProxyType", "FrameLocalsProxy"),
                    ("NoneType", "NoneType"),
                    ("FunctionType", "function"),
                    ("LambdaType", "function"),
                    ("BuiltinFunctionType", "builtin_function_or_method"),
                    ("MethodType", "method"),
                    ("ModuleType", "module"),
                    ("GeneratorType", "generator"),
                    ("CoroutineType", "coroutine"),
                    ("AsyncGeneratorType", "async_generator"),
                    ("UnionType", "UnionType"),
                    ("GenericAlias", "GenericAlias"),
                    ("SimpleNamespace", "SimpleNamespace"),
                ] {
                    attrs.put(name, self.classes[kind].clone());
                }
            }
            "abc" => {
                attrs.put("__file__", V::str("<stdlib>/abc.py"));
                let data = V::dict();
                data.put("__module__", V::str(n));
                data.put("__slots__", V::tuple(Vec::new()));
                let meta_attrs = V::dict();
                meta_attrs.put("_abc_meta", V::TRUE);
                meta_attrs.put("_abc_registry_clear", V::native("@__abc_registry_clear"));
                meta_attrs.put("_abc_caches_clear", V::native("@__abc_caches_clear"));
                meta_attrs.put("__instancecheck__", V::native("@__abc_instancecheck"));
                meta_attrs.put("__subclasscheck__", V::native("@__abc_subclasscheck"));
                meta_attrs.put("__module__", V::str(n));
                let meta =
                    self.make_class("ABCMeta", vec![self.classes["type"].clone()], meta_attrs)?;
                let abc =
                    self.type_new(&meta, &[V::str("ABC"), V::tuple(vec![]), data], &Kw::new())?;
                attrs.put("ABCMeta", meta);
                attrs.put("ABC", abc);
                export(
                    attrs,
                    n,
                    "abstractmethod abstractproperty abstractclassmethod abstractstaticmethod update_abstractmethods get_cache_token",
                );
            }
            "collections.abc" => {
                for name in ABCS.split_whitespace() {
                    let data = V::dict();
                    data.put("__module__", V::str(n));
                    data.put("_is_abc", V::TRUE);
                    attrs.put(
                        name,
                        self.make_class(name, vec![self.classes["object"].clone()], data)?,
                    );
                }
            }
            "typing" => {
                let data = V::dict();
                data.put("__module__", V::str("typing"));
                data.put("__slots__", V::tuple(vec![]));
                for (key, name) in [
                    ("__class_getitem__", "typing._generic_class_getitem"),
                    ("__init_subclass__", "typing._generic_init_subclass"),
                ] {
                    data.put(key, V::new(Obj::ClassMethod(V::native(name), V::dict())));
                }
                attrs.put(
                    "Generic",
                    self.make_class("Generic", vec![self.classes["object"].clone()], data)?,
                );
                for name in [
                    "TypeVar",
                    "TypeVarTuple",
                    "ParamSpec",
                    "ParamSpecArgs",
                    "ParamSpecKwargs",
                    "TypeAliasType",
                ] {
                    attrs.put(name, self.classes[name].clone());
                }
                attrs.put("Union", self.classes["UnionType"].clone());
                attrs.put("NoDefault", self.no_default.clone());
                export(attrs, "_typing", "_idfunc");
            }
            _ => return Err(unsupported(n)),
        }
        ok()
    }
    pub fn typing_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        match n {
            "abc.get_cache_token" => {
                arity(n, args, 0, 0)?;
                Ok(V::int(self.abc_token))
            }
            "abc.update_abstractmethods" => {
                arity(n, args, 1, 1)?;
                if args[0]
                    .attrs()
                    .is_some_and(|d| d.attr("__abstractmethods__").is_some())
                {
                    self.refresh_abstract_methods(&args[0])?
                }
                Ok(args[0].clone())
            }
            "abc.abstractproperty" | "abc.abstractclassmethod" | "abc.abstractstaticmethod" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                self.set_attr(&args[0], "__isabstractmethod__", &V::TRUE)?;
                self.construct(&n["abc.abstract".len()..], args, kw)
            }
            "_typing._idfunc" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                Ok(args[0].clone())
            }
            "typing._generic_class_getitem" | "typing._generic_init_subclass" => {
                let module = self.import("typing")?;
                let f = self.get_attr(&module, &n[7..])?;
                self.call(&f, args, kw)
            }
            "abc.abstractmethod" => {
                arity(n, args, 1, 1)?;
                self.set_attr(&args[0], "__isabstractmethod__", &V::TRUE)?;
                Ok(args[0].clone())
            }
            "TypeAliasType" => {
                arity(n, args, 0, 2)?;
                let [name, value, params, qual] =
                    named(n, args, kw, ["name", "value", "type_params", "qualname"], 2)?;
                let name = name.unwrap().as_str()?;
                let qual = qual
                    .filter(|v| !v.is_none())
                    .map(V::as_str)
                    .transpose()?
                    .unwrap_or(name);
                let module = self
                    .stack
                    .last()
                    .and_then(|s| s.env.as_env().globals.attr("__name__"))
                    .unwrap_or_default();
                self.make_alias(
                    name,
                    qual,
                    value.unwrap(),
                    params.cloned().unwrap_or_else(|| V::tuple(vec![])),
                    module,
                )
            }
            "TypeVar" | "ParamSpec" | "TypeVarTuple" => {
                if let Some(name) = kw.get("name") {
                    if !args.is_empty() {
                        return Err(ty(format!("{n}() got multiple values for argument 'name'")));
                    }
                    let mut options = kw.clone();
                    options.shift_remove("name");
                    return self.typing_call(n, std::slice::from_ref(name), &options);
                }
                arity(n, args, 1, if n == "TypeVar" { usize::MAX } else { 1 })?;
                keywords(
                    n,
                    kw,
                    &[
                        "bound",
                        "covariant",
                        "contravariant",
                        "infer_variance",
                        "default",
                    ],
                )?;
                let flag = |cx: &mut Vm, key: &str| {
                    kw.get(key)
                        .map(|v| cx.truth(v))
                        .transpose()
                        .map(|v| v.unwrap_or(false))
                };
                let covariant = flag(self, "covariant")?;
                let contravariant = flag(self, "contravariant")?;
                let infer = flag(self, "infer_variance")?;
                if covariant && contravariant {
                    return Err(value_error("Bivariant types are not supported."));
                }
                if infer && (covariant || contravariant) {
                    return Err(value_error(
                        "Variance cannot be specified with infer_variance.",
                    ));
                }
                if args.len() > 1 && kw.get("bound").is_some_and(|v| !v.is_none()) {
                    return Err(ty("Constraints cannot be combined with bound=..."));
                }
                let kind = if n == "TypeVarTuple" {
                    2
                } else if n == "ParamSpec" {
                    1
                } else if args.len() > 1 {
                    3
                } else {
                    0
                };
                if kind == 3 && args.len() == 2 {
                    return Err(ty("a single constraint is not allowed"));
                }
                let mut bound = if kind == 3 {
                    V::tuple(args[1..].to_vec())
                } else {
                    kw.get("bound").cloned().unwrap_or_default()
                };
                if n == "TypeVar"
                    && !bound.is_none()
                    && let Some(check) = self
                        .modules
                        .attr("typing")
                        .and_then(|m| m.attrs()?.attr("_type_check"))
                {
                    if kind == 3 {
                        let mut checked = vec![];
                        for value in &args[1..] {
                            checked.push(self.call(
                                &check,
                                &[value.clone(), V::str("Constraints must be types.")],
                                &Kw::new(),
                            )?)
                        }
                        bound = V::tuple(checked);
                    } else {
                        bound = self.call(
                            &check,
                            &[bound, V::str("Bound must be a type.")],
                            &Kw::new(),
                        )?;
                    }
                }
                let param = self.type_parameter(kind, &args[0], &bound, &V::NONE)?;
                let data = param.attrs().unwrap();
                data.put(
                    "__module__",
                    self.stack
                        .last()
                        .and_then(|s| s.env.as_env().globals.attr("__name__"))
                        .unwrap_or_default(),
                );
                let prefix = if covariant {
                    "+"
                } else if contravariant {
                    "-"
                } else if infer {
                    ""
                } else {
                    "~"
                };
                data.put("_display", V::str(format!("{prefix}{}", args[0].as_str()?)));
                data.put("__infer_variance__", V::bool(infer));
                data.put("__covariant__", V::bool(covariant));
                data.put("__contravariant__", V::bool(contravariant));
                if let Some(d) = kw.get("default") {
                    data.put("__default__", d.clone());
                }
                let default = data.attr("__default__").unwrap_or_default();
                data.put("evaluate_default", self.evaluator(&default, &args[0]));
                Ok(param)
            }
            "ParamSpecArgs" | "ParamSpecKwargs" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let info = V::dict();
                let suffix = if n == "ParamSpecArgs" {
                    "args"
                } else {
                    "kwargs"
                };
                if args[0].type_name() == "ParamSpec" {
                    return self.get_attr(&args[0], suffix);
                }
                info.put("__origin__", args[0].clone());
                info.put(
                    "_display",
                    V::str(format!("{}.{suffix}", self.repr(&args[0])?)),
                );
                Ok(record(n, info))
            }
            "SimpleNamespace" => {
                let attrs = V::dict();
                self.initialize_namespace(&attrs, args, kw)?;
                Ok(record("SimpleNamespace", attrs))
            }
            _ => Err(unsupported(format!("typing operation {n}"))),
        }
    }
    pub fn prepare_parameter(&mut self, p: &V, method: &str, args: &[V], kw: &Kw) -> Py {
        let prepare = method == "__typing_prepare_subst__";
        let count = if prepare { 2 } else { 1 };
        arity(method, args, count, count)?;
        no_kw(method, kw)?;
        let target = match (p.type_name().as_ref(), prepare) {
            ("TypeVar", false) => "_typevar_subst",
            ("ParamSpec", false) => "_paramspec_subst",
            ("ParamSpec", true) => "_paramspec_prepare_subst",
            ("TypeVarTuple", true) => "_typevartuple_prepare_subst",
            ("TypeVarTuple", false) => {
                return Err(ty("Substitution of bare TypeVarTuple is not supported"));
            }
            _ => {
                let parameters = self.get_attr(&args[0], "__parameters__")?;
                let params = self.collect_iter(&parameters)?;
                let i = params
                    .iter()
                    .position(|v| v.identical(p))
                    .ok_or_else(|| value_error("type variable is not a parameter"))?;
                let n = self.length(&args[1])?;
                if i < n {
                    return Ok(args[1].clone());
                }
                if i == n {
                    let default = self.get_attr(p, "__default__")?;
                    if !default.identical(&self.no_default) {
                        return self.binary("+", &args[1], &V::tuple(vec![default]));
                    }
                }
                return Err(ty(format!(
                    "Too few arguments for {}; actual {n}, expected at least {}",
                    self.repr(&args[0])?,
                    i + 1
                )));
            }
        };
        let module = self.import("typing")?;
        let function = self.get_attr(&module, target)?;
        let mut values = vec![p.clone()];
        values.extend_from_slice(args);
        self.call(&function, &values, kw)
    }
    pub fn type_scope(&self, parent: V, types: &V) -> V {
        if types.is_none() {
            return parent;
        }
        let globals = parent.as_env().globals.clone();
        V::new(Obj::Env(Env {
            cells: V::NONE,
            builtins: parent.as_env().builtins.clone(),
            parent,
            vars: types.clone(),
            globals,
            code: u32::MAX,
        }))
    }
    pub fn param_tuple(&self, types: &V) -> V {
        V::tuple(types.map().map_or_else(
            |_| vec![],
            |m| m.snapshot().into_iter().map(|(_, v)| v).collect(),
        ))
    }
    fn evaluator(&self, value: &V, name: &V) -> V {
        if let Some(Obj::Deferred(f)) = value.obj() {
            if let Some(Obj::Function(thunk)) = f.obj() {
                thunk.metadata.put("__name__", name.clone())
            }
            return f.clone();
        }
        let data = V::dict();
        data.put("_value", value.clone());
        record("_ConstEvaluator", data)
    }
    pub fn type_parameter(&self, kind: u32, name: &V, bound: &V, default: &V) -> Py {
        name.as_str()?;
        let attrs = V::dict();
        attrs.put("__name__", name.clone());
        attrs.put("_display", name.clone());
        attrs.put("__module__", V::str("typing"));
        attrs.put(
            "evaluate_default",
            if default.is_none() {
                V::NONE
            } else {
                self.evaluator(default, name)
            },
        );
        if matches!(kind, 0 | 3) {
            attrs.put(
                "evaluate_bound",
                if kind == 0 && !bound.is_none() {
                    self.evaluator(bound, name)
                } else {
                    V::NONE
                },
            );
            attrs.put(
                "evaluate_constraints",
                if kind == 3 {
                    self.evaluator(bound, name)
                } else {
                    V::NONE
                },
            );
        }
        attrs.put("__bound__", if kind == 3 { V::NONE } else { bound.clone() });
        attrs.put(
            "__constraints__",
            if kind == 3 {
                bound.clone()
            } else {
                V::tuple(vec![])
            },
        );
        attrs.put(
            "__default__",
            if default.is_none() {
                self.no_default.clone()
            } else {
                default.clone()
            },
        );
        attrs.put("__infer_variance__", V::TRUE);
        attrs.put("__covariant__", V::FALSE);
        attrs.put("__contravariant__", V::FALSE);
        Ok(record(
            match kind {
                1 => "ParamSpec",
                2 => "TypeVarTuple",
                _ => "TypeVar",
            },
            attrs,
        ))
    }
    pub fn type_alias(&mut self, frame: &Frame, name: &str, value: &V, params: &V) -> Py {
        let parent = &self.program.functions[frame.code as usize];
        let qual = match parent.scope {
            abi::Scope::Module => name.to_owned(),
            abi::Scope::Class => format!("{}.{name}", parent.qualname),
            _ => format!("{}.<locals>.{name}", parent.qualname),
        };
        self.make_alias(
            name,
            &qual,
            value,
            self.param_tuple(params),
            frame.globals().attr("__name__").unwrap_or_default(),
        )
    }
    fn make_alias(&mut self, name: &str, qual: &str, value: &V, params: V, module: V) -> Py {
        let Some(Obj::Tuple(declared)) = params.obj() else {
            return Err(ty("type_params must be a tuple"));
        };
        let mut parameters = Vec::new();
        let mut have_default = false;
        for p in declared {
            if !matches!(p.obj(),Some(Obj::Record{kind,..}) if matches!(kind.as_str(),"TypeVar"|"TypeVarTuple"|"ParamSpec"))
            {
                return Err(ty(format!("Expected a type param, got {}", self.repr(p)?)));
            }
            let has_default = p
                .attrs()
                .and_then(|a| a.attr("__default__"))
                .is_some_and(|v| !v.identical(&self.no_default));
            if have_default && !has_default {
                return Err(ty(format!(
                    "non-default type parameter '{}' follows default type parameter",
                    self.repr(p)?
                )));
            }
            have_default |= has_default;
            if p.type_name() == "TypeVarTuple" {
                let it = self.iter(p)?;
                parameters.push(
                    self.next(&it)?
                        .ok_or_else(|| ty("empty variadic parameter"))?,
                )
            } else {
                parameters.push(p.clone())
            }
        }
        let attrs = V::dict();
        attrs.put("__name__", V::str(name));
        attrs.put("__qualname__", V::str(qual));
        attrs.put("_display", V::str(qual));
        attrs.put("__value__", value.clone());
        attrs.put("evaluate_value", self.evaluator(value, &V::str(name)));
        attrs.put("__parameters__", V::tuple(parameters));
        attrs.put("__type_params__", params);
        attrs.put("__module__", module);
        Ok(record("TypeAliasType", attrs))
    }
    pub fn resolve_annotations(&mut self, d: &V) -> Py {
        let mut changes = vec![];
        for (key, value) in d.map()?.snapshot() {
            if let Some(Obj::Deferred(fun)) = value.obj() {
                changes.push((key, self.call0(fun)?));
            }
        }
        // Failed evaluation is retryable. Publish the values only after the
        // whole namespace succeeded, preserving the single cached dictionary.
        for (key, v) in changes {
            d.put(key.as_str()?, v);
        }
        Ok(d.clone())
    }
    pub fn type_label(&mut self, v: &V) -> Py<String> {
        if let Some(Obj::Record { kind, attrs }) = v.obj()
            && kind == "TypeAliasType"
        {
            let module = attrs.attr("__module__").unwrap_or_default();
            let name = attrs.attr("__qualname__").unwrap_or_default();
            return Ok(
                if let Some(m) = module.text().filter(|m| *m != "builtins") {
                    format!("{m}.{}", name.as_str()?)
                } else {
                    name.as_str()?.to_owned()
                },
            );
        }
        if let Some(Obj::List(items)) = v.obj() {
            let count = items.borrow().len();
            let mut names = vec![];
            for i in 0..count {
                // Rendering an earlier argument can run arbitrary __repr__.
                let item = items
                    .borrow()
                    .get(i)
                    .cloned()
                    .ok_or_else(|| index_error("list index out of range"))?;
                names.push(if item.identical(v) {
                    "[...]".to_owned()
                } else if matches!(item.obj(), Some(Obj::List(_))) {
                    self.repr(&item)?
                } else {
                    self.type_label(&item)?
                })
            }
            return Ok(format!("[{}]", names.join(", ")));
        }
        if let Some(Obj::Class(c)) = v.obj() {
            if c.name == "NoneType" {
                return Ok("None".into());
            }
            let module = c.attrs.attr("__module__");
            if let Some(m) = module
                .as_ref()
                .and_then(V::text)
                .filter(|m| *m != "builtins")
            {
                return Ok(format!("{m}.{}", c.qualname.borrow().as_str()?));
            }
            return Ok(c.name.clone());
        }
        if let Some(Obj::Function(f)) = v.obj() {
            let name = f.metadata.attr("__qualname__").unwrap_or_default();
            let module = f.metadata.attr("__module__").unwrap_or_default();
            return Ok(
                if let Some(m) = module.text().filter(|m| *m != "builtins") {
                    format!("{m}.{}", name.as_str()?)
                } else {
                    name.as_str()?.to_owned()
                },
            );
        }
        if v.id() == abi::ELLIPSIS {
            return Ok("...".into());
        }
        self.repr(v)
    }
}
impl V {
    pub fn type_expression(&self) -> bool {
        self.class_name().is_some()
            || matches!(self.obj(),Some(Obj::Record{kind,..}) if matches!(kind.as_str(),"_SpecialForm"|"TypeVar"|"GenericAlias"|"TypeAliasType"|"UnionType"|"NewType"|"sentinel"))
    }
}

impl Vm {
    pub fn annotator(&self, raw: &V) -> V {
        if raw.is_dict() && raw.map().is_ok_and(|m| m.len() > 0) {
            V::builtin_method(
                "__annotate__",
                &raw.copy_namespace().expect("annotation dictionary"),
            )
        } else {
            V::NONE
        }
    }
    pub fn evaluate_annotations(&mut self, annotate: &V) -> Py {
        let result = self.call1(annotate, &V::int(1))?;
        if !result.is_dict() {
            return Err(ty(format!(
                "__annotate__() must return a dict, not {}",
                result.type_name()
            )));
        }
        Ok(result)
    }
    pub fn annotation_expressions(&self, hook: &V) -> Py {
        let expression = |v: &V| -> Option<V> {
            let fun = if let Some(Obj::Deferred(f)) = v.obj() {
                f
            } else {
                v
            };
            let Obj::Function(thunk) = fun.obj()? else {
                return None;
            };
            let expr = self.program.functions[thunk.code.get() as usize]
                .annotation_text
                .as_ref()?;
            Some(V::tuple(vec![V::str(expr), fun.clone()]))
        };
        if let Some(Obj::Bound(f, raw)) = hook.obj()
            && matches!(f.obj(),Some(Obj::Native(n)) if n=="@__annotate__")
        {
            let result = V::dict();
            for (k, v) in raw.map()?.snapshot() {
                if v.text().is_some() {
                    result.put(k.as_str()?, v);
                    continue;
                }
                let Some(pair) = expression(&v) else {
                    return Ok(V::NONE);
                };
                result.put(k.as_str()?, pair);
            }
            return Ok(result);
        }
        Ok(expression(hook).unwrap_or_default())
    }
    pub fn annotation_text(&mut self, obj: &V) -> Py {
        let hook = self.get_optional(obj, "__annotate__")?.unwrap_or_default();
        let result = V::dict();
        if let Some(Obj::Bound(f, raw)) = hook.obj()
            && matches!(f.obj(),Some(Obj::Native(n)) if n=="@__annotate__")
        {
            for (k, v) in raw.map()?.snapshot() {
                if let Some(Obj::Deferred(fun)) = v.obj()
                    && let Some(Obj::Function(thunk)) = fun.obj()
                {
                    let expr = self.program.functions[thunk.code.get() as usize]
                        .annotation_text
                        .as_deref()
                        .unwrap_or("");
                    result.put(k.as_str()?, V::str(expr));
                } else {
                    result.put(k.as_str()?, v);
                }
            }
        } else if let Some(annotations) = self.get_optional(obj, "__annotations__")? {
            for (k, v) in annotations.map()?.snapshot() {
                let label = if let Some(s) = v.text() {
                    s.to_owned()
                } else {
                    self.type_label(&v)?
                };
                result.put(k.as_str()?, V::str(label));
            }
        }
        Ok(result)
    }
}
