use super::*;
mod format;
pub(crate) use format::general;
mod percent;
pub fn float_text(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    let s = format!("{x:?}");
    if let Some((m, e)) = s.split_once('e')
        && let Ok(e) = e.parse::<i32>()
    {
        return format!("{m}e{e:+03}");
    }
    s
}
pub(crate) use pytext::quote;
pub(super) fn escaped(c: char) -> String {
    pytext::escaped(c as u32)
}
pub fn byte_repr(b: &[u8]) -> String {
    quote(
        &b.iter().map(|&v| v as char).collect::<String>(),
        true,
        true,
    )
}
fn escape_non_ascii(text: &str) -> String {
    pytext::units(text)
        .map(|unit| {
            if unit.is_ascii() {
                unit.to_string()
            } else {
                pytext::escaped(pytext::point(unit))
            }
        })
        .collect()
}
fn plain_float(d: f64) -> String {
    float_text(d).trim_end_matches(".0").to_owned()
}
fn complex_text(x: f64, y: f64) -> String {
    let a = plain_float(x);
    let b = plain_float(y);
    if x == 0.0 && !x.is_sign_negative() {
        format!("{b}j")
    } else if b.starts_with('-') {
        format!("({a}{b}j)")
    } else {
        format!("({a}+{b}j)")
    }
}
impl Vm {
    pub fn str_call(&mut self, args: &[V], kw: &Kw) -> Py {
        if args.len() > 3 && kw.is_empty() {
            return Err(ty(format!(
                "str expected at most 3 arguments, got {}",
                args.len()
            )));
        }
        if args.len() + kw.len() > 3 {
            return Err(ty(format!(
                "str() takes at most 3 arguments ({} given)",
                args.len() + kw.len()
            )));
        }
        let names = ["object", "encoding", "errors"];
        for (i, name) in names.iter().take(args.len()).enumerate() {
            if kw.contains_key(*name) {
                return Err(ty(format!(
                    "argument for str() given by name ('{name}') and position ({})",
                    i + 1
                )));
            }
        }
        let [object, encoding, errors] = named("str", args, kw, names, 0)?;
        for (name, v) in [("encoding", encoding), ("errors", errors)] {
            if let Some(v) = v
                && v.text().is_none()
            {
                return Err(ty(format!(
                    "str() argument '{name}' must be str, not {}",
                    v.type_name()
                )));
            }
        }
        let Some(x) = object else {
            return Ok(V::str(""));
        };
        if encoding.is_some() || errors.is_some() {
            if x.text().is_some() {
                return Err(ty("decoding str is not supported"));
            }
            return self.decode_bytes(
                methods::binary::bytes_data(x)?,
                encoding.and_then(V::text).unwrap_or("utf-8"),
                errors.and_then(V::text),
            );
        }
        self.text_result(x, "str")
    }
    // Preserve a str subclass returned by user conversion hooks at the public
    // API boundary. Formatting into a larger string only needs its characters.
    pub fn text_result(&mut self, x: &V, kind: &str) -> Py {
        if kind == "str" && matches!(x.obj(), Some(Obj::Str(_))) {
            return Ok(x.clone());
        }
        if x.is_user() || x.fault().is_some() || x.class_name().is_some() {
            let mut method = None;
            if kind == "str" {
                method = self.special(x, "__str__")?;
            }
            if method.is_none() && (kind != "str" || x.payload().is_none() && x.fault().is_none()) {
                method = self.special(x, "__repr__")?;
            }
            if let Some(hook) = method {
                let value = self.call0(&hook)?;
                let text = value.text().ok_or_else(|| {
                    ty(format!(
                        "__{}__ returned non-string (type {})",
                        if kind == "str" { "str" } else { "repr" },
                        value.type_name()
                    ))
                })?;
                if kind == "ascii" && !text.is_ascii() {
                    return Ok(V::str(escape_non_ascii(text)));
                }
                return Ok(value);
            }
        }
        match kind {
            "str" => self.string(x),
            "repr" => self.repr(x),
            _ => self.ascii(x),
        }
        .map(V::str)
    }
    pub fn ascii(&mut self, x: &V) -> Py<String> {
        Ok(escape_non_ascii(&self.repr(x)?))
    }
    pub fn string(&mut self, x: &V) -> Py<String> {
        if let Some(target) = x.proxy_value()? {
            return self.string(&target);
        }
        if let Some(Obj::Record { kind, attrs }) = x.obj()
            && kind == "Segment"
            && let Some(s) = attrs.attr("_text")
        {
            return Ok(s.as_str()?.to_owned());
        }
        if let Some(Obj::Str(s)) = x.obj() {
            return Ok(s.to_string());
        }
        if let Some(Obj::Proxy(d)) = x.obj() {
            return self.string(d);
        }
        if (x.is_user() || x.fault().is_some() || x.class_name().is_some())
            && let Some(m) = self.special(x, "__str__")?
        {
            return Ok(self.call0(&m)?.as_str()?.to_owned());
        }
        if let Some(data) = x.payload()
            && data.text().is_some()
        {
            return self.string(data);
        }
        if x.fault().is_some() {
            return self.exception_text(x);
        }
        self.repr(x)
    }
    pub fn class_repr(x: &V) -> Py<String> {
        let Some(Obj::Class(c)) = x.obj() else {
            return Err(ty("type.__repr__ requires a type"));
        };
        let module = c
            .attrs
            .attr("__module__")
            .and_then(|v| v.text().map(str::to_owned));
        let prefix = module
            .filter(|s| s != "builtins")
            .map(|s| format!("{s}."))
            .unwrap_or_default();
        Ok(format!(
            "<class '{prefix}{}'>",
            c.qualname.borrow().as_str()?
        ))
    }
    pub fn repr(&mut self, x: &V) -> Py<String> {
        match x.id() {
            abi::NONE => return Ok("None".into()),
            abi::TRUE => return Ok("True".into()),
            abi::FALSE => return Ok("False".into()),
            abi::NOT_IMPLEMENTED => return Ok("NotImplemented".into()),
            abi::ELLIPSIS => return Ok("Ellipsis".into()),
            _ => {}
        }
        if let Some(i) = x.small() {
            return Ok(i.to_string());
        }
        if !self.repr_stack.insert(x.id()) {
            // Only the built-in containers provide automatic cycle markers.
            // A user __repr__ can implement its own guard, or recurse normally.
            if x.is_user() {
                let cls = self.type_of(x)?;
                if self.class_lookup(&cls, "__repr__").is_some() {
                    let depth = self.repr_stack.len() + self.stack.len();
                    if depth >= self.recursion_limit || self.stack_exhausted() {
                        return Err(err(
                            "RecursionError",
                            "maximum recursion depth exceeded while getting the repr of an object",
                        ));
                    }
                    return self.heap_repr(x);
                }
            }
            if x.namespace().is_some() {
                return Ok(if x.is_user() {
                    format!("{}(...)", x.type_name())
                } else {
                    "namespace(...)".into()
                });
            }
            if x.storage().is_set() {
                return Ok(format!("{}(...)", x.type_name()));
            }
            return Ok(match x.obj() {
                Some(Obj::List(_)) => "[...]",
                Some(Obj::Tuple(_)) => "(...)",
                Some(Obj::Dict(..) | Obj::FrameLocals(_)) => "{...}",
                _ => "...",
            }
            .into());
        }
        let val = if self.repr_stack.len() + self.stack.len() >= self.recursion_limit
            || self.stack_exhausted()
        {
            Err(err(
                "RecursionError",
                "maximum recursion depth exceeded while getting the repr of an object",
            ))
        } else {
            self.heap_repr(x)
        };
        self.repr_stack.remove(&x.id());
        val
    }
    fn repr_seq(&mut self, xs: &[V]) -> Py<String> {
        Ok(xs
            .iter()
            .map(|x| self.repr(x))
            .collect::<Py<Vec<_>>>()?
            .join(", "))
    }
    fn partial_repr(&mut self, state: &RefCell<value::PartialData>, name: &str) -> Py<String> {
        let p = state.borrow().clone();
        let mut parts = vec![self.repr(&p.func)?];
        if let Some(Obj::Tuple(items)) = p.args.obj() {
            for v in items {
                parts.push(self.repr(v)?);
            }
        }
        for (k, v) in p.keywords.map()?.snapshot() {
            parts.push(format!("{}={}", self.string(&k)?, self.repr(&v)?));
        }
        Ok(format!("{name}({})", parts.join(", ")))
    }
    fn module_repr(&mut self, attrs: &V) -> Py<String> {
        let spec = attrs.attr("__spec__").filter(|s| !s.is_none());
        let field = |n: &str| spec.as_ref().and_then(|s| s.attrs()?.attr(n));
        let name = field("name")
            .or_else(|| attrs.attr("__name__"))
            .unwrap_or_else(|| V::str("?"));
        let label = self.repr(&name)?;
        let (origin, loader) = if spec.is_some() {
            (field("origin"), field("loader"))
        } else {
            (attrs.attr("__file__"), attrs.attr("__loader__"))
        };
        if let Some(file) = origin.filter(|v| !v.is_none()) {
            if spec.is_none() || field("has_location").is_some_and(|v| v.identical(&V::TRUE)) {
                return Ok(format!("<module {label} from {}>", self.repr(&file)?));
            }
            return Ok(format!("<module {label} ({})>", self.string(&file)?));
        }
        if let Some(loader) = loader.filter(|v| !v.is_none()) {
            let namespace = self
                .modules
                .attr("importlib.machinery")
                .and_then(|m| m.attrs()?.attr("NamespaceLoader"));
            let search = if let Some(cls) = namespace
                && self.subtype(&self.type_of(&loader)?, &cls)
            {
                self.get_optional(&loader, "_path")?
            } else if matches!(loader.obj(),Some(Obj::Record{kind,..}) if kind=="_NativeLoader") {
                field("submodule_search_locations")
            } else {
                None
            };
            if let Some(paths) = search.filter(|v| !v.is_none()) {
                return Ok(format!(
                    "<module {label} (namespace) from {}>",
                    self.repr(&paths)?
                ));
            }
            return Ok(format!("<module {label} ({})>", self.repr(&loader)?));
        }
        Ok(format!("<module {label}>"))
    }

    fn heap_repr(&mut self, x: &V) -> Py<String> {
        let Some(o) = x.obj() else {
            return Err(unsupported("internal sentinel escaped into repr"));
        };
        Ok(match o {
            Obj::Future(_) => self.future_repr(x)?,
            Obj::Str(s) => quote(s, false, false),
            Obj::Bytes(b) => byte_repr(b),
            Obj::ByteArray(b) => format!("bytearray({})", byte_repr(&b.borrow())),
            Obj::Memory(m) => format!(
                "<{}memory at 0x{:x}>",
                if m.active().is_ok() { "" } else { "released " },
                x.id()
            ),
            Obj::Float(f) => float_text(*f),
            Obj::Complex(a, b) => complex_text(*a, *b),
            Obj::Big(n) => self.integer_string(n)?,
            Obj::List(l) => {
                let mut result = String::from("[");
                let mut pos = 0;
                loop {
                    // __repr__ may delete this element or append more.
                    let item = l.borrow().get(pos).cloned();
                    let Some(item) = item else { break };
                    if pos != 0 {
                        result.push_str(", ");
                    }
                    result.push_str(&self.repr(&item)?);
                    pos += 1;
                }
                result.push(']');
                result
            }
            Obj::Tuple(t) => format!(
                "({}{})",
                self.repr_seq(t)?,
                if t.len() == 1 { "," } else { "" }
            ),
            Obj::Dict(m, frozen) => {
                let mut items = vec![];
                for (k, v) in m.snapshot() {
                    items.push(format!("{}: {}", self.repr(&k)?, self.repr(&v)?));
                }
                let s = format!("{{{}}}", items.join(", "));
                if *frozen && items.is_empty() {
                    "frozendict()".into()
                } else if *frozen {
                    format!("frozendict({s})")
                } else {
                    s
                }
            }
            Obj::Set(m, frozen) => {
                if m.len() == 0 {
                    format!("{}()", x.type_name())
                } else {
                    let s = format!(
                        "{{{}}}",
                        self.repr_seq(&m.snapshot().into_iter().map(|p| p.0).collect::<Vec<_>>())?
                    );
                    if *frozen {
                        format!("frozenset({s})")
                    } else {
                        s
                    }
                }
            }
            Obj::Iter(cell) if matches!(cell.kind, "count" | "repeat") => {
                let snapshot = cell.borrow().clone();
                match snapshot {
                    IteratorState::Count(v, step) => {
                        let start = self.repr(&v)?;
                        if step.small() == Some(1) {
                            format!("count({start})")
                        } else {
                            format!("count({start}, {})", self.repr(&step)?)
                        }
                    }
                    IteratorState::Repeat(v, times) => {
                        let item = self.repr(&v)?;
                        if let Some(n) = times {
                            format!("repeat({item}, {n})")
                        } else {
                            format!("repeat({item})")
                        }
                    }
                    _ => format!("<itertools.{} object at 0x{:x}>", cell.kind, x.id()),
                }
            }
            Obj::Hash(state) => format!(
                "<{} HASH object @ {:#x}>",
                state.borrow().params().0,
                x.id()
            ),
            Obj::Range(range) => {
                let [a, b, c] = range.as_ref();
                if c.is_one() {
                    format!("range({a}, {b})")
                } else {
                    format!("range({a}, {b}, {c})")
                }
            }
            Obj::Super(state) => {
                let state = state.borrow();
                let start = state[0].class_name().unwrap_or("NULL");
                let what = state[2]
                    .class_name()
                    .map_or_else(|| "NULL".into(), |c| format!("<{c} object>"));
                format!("<super: <class '{start}'>, {what}>")
            }
            Obj::Slice(a, b, c) => format!(
                "slice({}, {}, {})",
                self.repr(a)?,
                self.repr(b)?,
                self.repr(c)?
            ),
            Obj::FrameLocals(env) => self.repr(&self.locals_snapshot(env.as_env())?)?,
            Obj::Proxy(d) => format!("mappingproxy({})", self.repr(d)?),
            Obj::WeakRef(reference) if reference.proxy.is_some() => {
                if let Some(o) = reference.upgrade() {
                    format!(
                        "<weakproxy at 0x{:x}; to '{}' at 0x{:x}>",
                        x.id(),
                        o.type_name(),
                        o.id()
                    )
                } else {
                    format!("<weakproxy at 0x{:x}; dead>", x.id())
                }
            }
            Obj::WeakRef(reference) => {
                if let Some(o) = reference.upgrade() {
                    let name = if o.is_user() {
                        self.special(&o, "__name__")?
                    } else {
                        self.get_optional(&o, "__name__")?
                    };
                    let name = name
                        .and_then(|s| s.text().map(|s| format!(" ({s})")))
                        .unwrap_or_default();
                    format!(
                        "<weakref at 0x{:x}; to '{}' at 0x{:x}{name}>",
                        x.id(),
                        o.type_name(),
                        o.id()
                    )
                } else {
                    format!("<weakref at 0x{:x}; dead>", x.id())
                }
            }
            Obj::Member(_, name, usize::MAX) if name == "__weakref__" => {
                format!("<attribute '{name}'>")
            }
            Obj::Member(cls, name, _) => format!(
                "<member '{name}' of '{}' objects>",
                cls.class_name().unwrap_or("object")
            ),
            Obj::Class(_) => {
                if let Some(m) = self.special(x, "__repr__")? {
                    return Ok(self.call0(&m)?.as_str()?.to_owned());
                }
                Self::class_repr(x)?
            }
            Obj::Instance { class, .. } => {
                let class = class.borrow().clone();
                if let Some(m) = self.special(x, "__repr__")? {
                    let result = self.call0(&m)?;
                    let Some(s) = result.text() else {
                        let name = self.get_attr(&class, "__qualname__")?;
                        return Err(ty(format!(
                            "{}.__repr__() must return a str, not {}",
                            name.as_str()?,
                            result.type_name()
                        )));
                    };
                    s.to_owned()
                } else if let Some(fields) = x.namespace() {
                    self.namespace_repr(x, fields)?
                } else if let Some(Obj::Partial(state)) = x.storage().obj() {
                    let name = self.get_attr(&class, "__qualname__")?;
                    let module = self.get_attr(&class, "__module__")?;
                    self.partial_repr(state, &format!("{}.{}", module.as_str()?, name.as_str()?))?
                } else if let Some(data) = x.payload() {
                    let text = self.repr(data)?;
                    if let Some(Obj::ByteArray(b)) = data.obj() {
                        format!("{}({})", x.type_name(), byte_repr(&b.borrow()))
                    } else if data.is_set() || data.frozen() && data.is_dict() {
                        if data.map()?.len() == 0 {
                            format!("{}()", x.type_name())
                        } else if data.frozen() {
                            format!("{}{}", x.type_name(), &text[data.type_name().len()..])
                        } else {
                            format!("{}({text})", x.type_name())
                        }
                    } else {
                        text
                    }
                } else {
                    let qualname = self.get_attr(&class, "__qualname__")?;
                    let module = self.get_attr(&class, "__module__")?;
                    let prefix = module
                        .text()
                        .filter(|name| *name != "builtins")
                        .map(|name| format!("{name}."))
                        .unwrap_or_default();
                    format!("<{prefix}{} object at 0x{:x}>", qualname.as_str()?, x.id())
                }
            }
            Obj::Exception(e) => {
                if let Some(m) = self.special(x, "__repr__")? {
                    self.call0(&m)?.as_str()?.into()
                } else {
                    self.exception_repr(e)?
                }
            }
            Obj::Pattern(pattern, attrs) => self.pattern_repr(pattern, attrs)?,
            Obj::Record { kind, .. } if kind == "Match" => self.match_repr(x)?,
            Obj::Module { attrs, .. } => self.module_repr(attrs)?,
            Obj::Native(symbol)
                if let Some((owner, method)) = symbol
                    .strip_prefix("@base:")
                    .and_then(|s| s.split_once(':')) =>
            {
                let kind = if x.type_name() == "wrapper_descriptor" {
                    "slot wrapper"
                } else {
                    "method"
                };
                format!("<{kind} '{method}' of '{owner}' objects>")
            }
            Obj::Cell(_) => {
                if let Some(value) = x.cell_value() {
                    format!(
                        "<cell at 0x{:x}: {} object at 0x{:x}>",
                        x.id(),
                        value.type_name(),
                        value.id()
                    )
                } else {
                    format!("<cell at 0x{:x}: empty>", x.id())
                }
            }
            Obj::Static(f, _) => format!("<staticmethod({})>", self.repr(f)?),
            Obj::ClassMethod(f, _) => format!("<classmethod({})>", self.repr(f)?),
            Obj::Native(name) => {
                format!("<built-in function {}>", name.rsplit('.').next().unwrap())
            }
            Obj::Function(f) => format!(
                "<function {} at 0x{:x}>",
                self.program.functions[f.code.get() as usize].qualname,
                x.id()
            ),
            Obj::Bound(f, obj) if let Some(Obj::Native(symbol)) = f.obj() => {
                let name = symbol.trim_start_matches('@').rsplit(':').next().unwrap();
                let prefix = if x.type_name() == "method-wrapper" {
                    format!("method-wrapper '{name}'")
                } else {
                    format!("built-in method {name}")
                };
                format!(
                    "<{prefix} of {} object at 0x{:x}>",
                    obj.type_name(),
                    obj.id()
                )
            }
            Obj::Bound(f, obj) if let Some(Obj::Function(fun)) = f.obj() => {
                let name = fun.metadata.attr("__qualname__").unwrap_or_else(|| {
                    V::str(&self.program.functions[fun.code.get() as usize].qualname)
                });
                format!("<bound method {} of {}>", name.as_str()?, self.repr(obj)?)
            }
            Obj::Bound(f, obj) => {
                let name = match self.get_optional(f, "__qualname__")? {
                    Some(q) => q,
                    None => self.get_optional(f, "__name__")?.unwrap_or_default(),
                };
                format!(
                    "<bound method {} of {}>",
                    name.text().unwrap_or("?"),
                    self.repr(obj)?
                )
            }
            Obj::View(..) => {
                let xs = self.collect_iter(x)?;
                format!("{}([{}])", x.type_name(), self.repr_seq(&xs)?)
            }
            Obj::Partial(state) => self.partial_repr(state, "functools.partial")?,
            Obj::Lazy(module, attr) => match attr.as_deref() {
                None | Some("") => format!("<lazy_import '{module}'>"),
                Some(name) => format!("<lazy_import '{module}.{name}'>"),
            },
            Obj::Sentinel(s) => s.clone(),
            Obj::Record { kind, attrs } if kind == "Template" => {
                let strings = attrs.attr("strings").unwrap_or_default();
                let fields = attrs.attr("interpolations").unwrap_or_default();
                format!(
                    "Template(strings={}, interpolations={})",
                    self.repr(&strings)?,
                    self.repr(&fields)?
                )
            }
            Obj::Record { kind, attrs } if kind == "Interpolation" => {
                let fields = ["value", "expression", "conversion", "format_spec"]
                    .map(|n| attrs.attr(n).unwrap_or_default());
                format!("Interpolation({})", self.repr_seq(&fields)?)
            }
            Obj::Record { kind, attrs } if kind == "GenericAlias" => self.alias_repr(attrs)?,
            Obj::Record { kind, attrs } if kind == "_ConstEvaluator" => format!(
                "<constevaluator {}>",
                self.repr(&attrs.attr("_value").unwrap_or_default())?
            ),
            Obj::Record { kind, attrs } if kind == "frame" => {
                let code = attrs.attr("f_code").unwrap_or_default();
                let file = self.get_attr(&code, "co_filename")?;
                let label = self.get_attr(&code, "co_name")?;
                let line = self.get_attr(x, "f_lineno")?;
                format!(
                    "<frame at 0x{:x}, file {}, line {}, code {}>",
                    x.id(),
                    self.repr(&file)?,
                    line.as_i64()?,
                    label.as_str()?
                )
            }
            Obj::Record { kind, attrs } if kind == "SimpleNamespace" => {
                self.namespace_repr(x, attrs)?
            }
            Obj::Record { attrs, .. } if let Some(display) = attrs.attr("_display") => {
                display.as_str()?.to_owned()
            }
            _ => format!("<{} object at 0x{:x}>", x.type_name(), x.id()),
        })
    }
    pub fn template(&mut self, values: &V) -> Py {
        let mut strings = vec![];
        let mut interpolations = vec![];
        let mut items = vec![];
        let mut current = String::new();
        for value in self.collect_iter(values)? {
            if let Some(text) = value.text() {
                current.push_str(text)
            } else {
                if !matches!(value.obj(),Some(Obj::Record{kind,..}) if kind=="Interpolation") {
                    return Err(ty(format!(
                        "Template.__new__ *args need to be of type 'str' or 'Interpolation', got {}",
                        value.type_name()
                    )));
                }
                strings.push(V::str(&current));
                current.clear();
                items.push(
                    value
                        .attrs()
                        .and_then(|a| a.attr("value"))
                        .unwrap_or_default(),
                );
                interpolations.push(value);
            }
        }
        strings.push(V::str(current));
        let attrs = V::dict();
        attrs.put("strings", V::tuple(strings));
        attrs.put("interpolations", V::tuple(interpolations));
        attrs.put("values", V::tuple(items));
        Ok(V::new(Obj::Record {
            kind: "Template".into(),
            attrs,
        }))
    }
}
