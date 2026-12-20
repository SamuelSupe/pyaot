use super::*;
use IteratorState as I;
mod types;

impl Vm {
    pub(crate) fn sys_stream(&self, name: &str, default: &V) -> Py {
        if let Some(module) = self.modules.attr("sys") {
            return module
                .attrs()
                .and_then(|a| a.attr(name))
                .ok_or_else(|| err("RuntimeError", format!("lost sys.{name}")));
        }
        Ok(default.clone())
    }
    fn print_part(&mut self, file: &V, part: &V) -> Py<()> {
        // A write lookup can run user code. Resolve it before __str__ on
        // each item, and preserve prior writes if a later conversion fails.
        let writer = self.get_attr(file, "write")?;
        let text = self.text_result(part, "str")?;
        self.call1(&writer, &text)?;
        Ok(())
    }
    fn print_objects(&mut self, args: &[V], kw: &Kw) -> Py {
        keywords("print", kw, &["sep", "end", "file", "flush"])?;
        let flush = match kw.get("flush") {
            Some(value) => self.truth(value)?,
            None => false,
        };
        let file = match kw.get("file").filter(|v| !v.is_none()) {
            Some(v) => v.clone(),
            None => self.sys_stream("stdout", &self.stdout)?,
        };
        if file.is_none() {
            return ok();
        }
        let delimiter = |key: &str, default: &str| match kw.get(key).filter(|v| !v.is_none()) {
            None => Ok(V::str(default)),
            Some(v) if v.text().is_some() => Ok(v.clone()),
            Some(v) => Err(ty(format!(
                "{key} must be None or a string, not {}",
                v.type_name()
            ))),
        };
        let sep = delimiter("sep", " ")?;
        let end = delimiter("end", "\n")?;
        for (i, value) in args.iter().enumerate() {
            if i != 0 {
                self.print_part(&file, &sep)?;
            }
            self.print_part(&file, value)?;
        }
        self.print_part(&file, &end)?;
        if flush {
            self.call_method(&file, "flush", &[])?;
        }
        ok()
    }
    pub fn is_callable(&mut self, x: &V) -> Py<bool> {
        if let Some(Obj::WeakRef(r)) = x.storage().obj() {
            return Ok(r.proxy.unwrap_or(true));
        }
        Ok(matches!(
            x.storage().obj(),
            Some(
                Obj::Native(_)
                    | Obj::Function(_)
                    | Obj::Class(_)
                    | Obj::Bound(..)
                    | Obj::Static(..)
                    | Obj::Partial(..)
            )
        ) || self.special(x, "__call__")?.is_some())
    }
    pub fn builtin_call(&mut self, name: &str, args: &[V], kw: &Kw) -> Py {
        if matches!(name, "eval" | "exec")
            && let Some(source) = args.first()
            && !matches!(
                source.storage().obj(),
                Some(Obj::Str(_) | Obj::Bytes(_) | Obj::ByteArray(_) | Obj::Code { .. })
            )
        {
            return Err(ty(format!(
                "{name}() arg 1 must be a string, bytes or code object"
            )));
        }
        if matches!(name, "eval" | "exec" | "compile") {
            return Err(unsupported(format!(
                "dynamic builtin {name} cannot execute source"
            )));
        }
        let none = V::NONE;
        let a = args.first().unwrap_or(&none);
        let b = args.get(1).unwrap_or(&none);
        if !matches!(
            name,
            "breakpoint"
                | "print"
                | "min"
                | "max"
                | "sum"
                | "sorted"
                | "round"
                | "pow"
                | "open"
                | "__import__"
                | "__lazy_import__"
        ) {
            no_kw(name, kw)?;
        }
        match name {
            "breakpoint" => {
                let sys = self.import("sys")?;
                let hook = self
                    .get_optional(&sys, "breakpointhook")?
                    .ok_or_else(|| err("RuntimeError", "lost sys.breakpointhook"))?;
                self.audit("builtins.breakpoint", std::slice::from_ref(&hook))?;
                self.call(&hook, args, kw)
            }
            "print" => self.print_objects(args, kw),
            "input" => {
                arity(name, args, 0, 1)?;
                let input = self.sys_stream("stdin", &self.stdin)?;
                let out = self.sys_stream("stdout", &self.stdout)?;
                if input.is_none() {
                    return Err(err("RuntimeError", "lost sys.stdin"));
                }
                if out.is_none() {
                    return Err(err("RuntimeError", "lost sys.stdout"));
                }
                if !args.is_empty() {
                    let s = self.string(a)?;
                    self.call_method(&out, "write", &[V::str(s)])?;
                }
                let _ = self.call_method(&out, "flush", &[]);
                let line = self.call_method(&input, "readline", &[])?;
                let text = line.as_str()?;
                if text.is_empty() {
                    return Err(err("EOFError", "EOF when reading a line"));
                }
                Ok(V::str(text.strip_suffix('\n').unwrap_or(text)))
            }
            "open" => self.open_file(args, kw),
            "len" => {
                arity(name, args, 1, 1)?;
                Ok(V::int(self.length(a)? as i64))
            }
            "repr" | "ascii" | "format" => {
                arity(name, args, 1, if name == "format" { 2 } else { 1 })?;
                if name == "format" {
                    self.format(a, 0, args.get(1).map(V::as_str).transpose()?.unwrap_or(""))
                        .map(V::str)
                } else {
                    self.text_result(a, name)
                }
            }
            "all" | "any" => {
                arity(name, args, 1, 1)?;
                let it = self.iter(a)?;
                let test = name == "any";
                while let Some(x) = self.next(&it)? {
                    if self.truth(&x)? == test {
                        return Ok(V::bool(test));
                    }
                }
                Ok(V::bool(!test))
            }
            "iter" => {
                arity(name, args, 1, 2)?;
                if args.len() == 1 {
                    self.iter(a)
                } else if self.is_callable(a)? {
                    Ok(V::iterator(I::Call(a.clone(), b.clone())))
                } else {
                    Err(ty("iter(v, w): v must be callable"))
                }
            }
            "next" => {
                arity(name, args, 1, 2)?;
                match self.next_raw(a) {
                    Err(e) if e.is_err("StopIteration") && args.len() == 2 => Ok(b.clone()),
                    v => v,
                }
            }
            "aiter" => {
                arity(name, args, 1, 1)?;
                no_kw(name, kw)?;
                let method = self.special(a, "__aiter__")?.ok_or_else(|| {
                    ty(format!(
                        "'{}' object is not an async iterable",
                        a.type_name()
                    ))
                })?;
                let it = self.call0(&method)?;
                if self.special(&it, "__anext__")?.is_none() {
                    return Err(ty(format!(
                        "aiter() returned not an async iterator of type '{}'",
                        it.type_name()
                    )));
                }
                Ok(it)
            }
            "anext" => {
                arity(name, args, 1, 2)?;
                no_kw(name, kw)?;
                let method = self.special(a, "__anext__")?.ok_or_else(|| {
                    ty(format!(
                        "'{}' object is not an async iterator",
                        a.type_name()
                    ))
                })?;
                let it = self.call0(&method)?;
                Ok(if let Some(default) = args.get(1) {
                    tasks::Await::anext(it, default.clone())
                } else {
                    it
                })
            }
            "sum" => {
                arity(name, args, 1, 2)?;
                keywords(name, kw, &["start"])?;
                if args.len() == 2 && kw.contains_key("start") {
                    return Err(ty("sum() got multiple values for argument 'start'"));
                }
                let start = args
                    .get(1)
                    .or_else(|| kw.get("start"))
                    .cloned()
                    .unwrap_or_else(|| V::int(0));
                self.sum_values(a, start)
            }
            "sorted" => {
                arity(name, args, 1, 1)?;
                let mut xs = self.collect_iter(a)?;
                self.sort(&mut xs, kw)?;
                Ok(V::list(xs))
            }
            "min" | "max" => {
                arity(name, args, 1, usize::MAX)?;
                keywords(name, kw, &["key", "default"])?;
                if args.len() > 1 && kw.contains_key("default") {
                    return Err(ty(
                        "cannot specify a default with multiple positional arguments",
                    ));
                }
                let it = if args.len() == 1 {
                    self.iter(a)?
                } else {
                    self.iter(&V::tuple(args.to_vec()))?
                };
                let key = kw.get("key").filter(|x| !x.is_none());
                let mut best = None::<(V, V)>;
                while let Some(v) = self.next(&it)? {
                    let k = if let Some(f) = key {
                        self.call1(f, &v)?
                    } else {
                        v.clone()
                    };
                    if let Some((prev, _)) = &best {
                        let cmp = self.compare(if name == "min" { "<" } else { ">" }, &k, prev)?;
                        if !self.truth(&cmp)? {
                            continue;
                        }
                    }
                    best = Some((k, v));
                }
                best.map(|v| v.1)
                    .or_else(|| kw.get("default").cloned())
                    .ok_or_else(|| value_error(format!("{name}() iterable argument is empty")))
            }
            "abs" => {
                arity(name, args, 1, 1)?;
                if let Some(i) = a.integer() {
                    Ok(V::big(i.abs()))
                } else if let Some(Obj::Complex(x, y)) = a.obj() {
                    let magnitude = x.hypot(*y);
                    if magnitude.is_infinite() && x.is_finite() && y.is_finite() {
                        return Err(overflow("absolute value too large"));
                    }
                    Ok(V::float(magnitude))
                } else if a.is_float() {
                    Ok(V::float(a.as_f64()?.abs()))
                } else if let Some(m) = self.special(a, "__abs__")? {
                    self.call0(&m)
                } else if let Some(value) = a.payload() {
                    self.builtin_call("abs", std::slice::from_ref(value), kw)
                } else {
                    Err(ty(format!(
                        "bad operand type for abs(): '{}'",
                        a.type_name()
                    )))
                }
            }
            "round" => self.round_number(args, kw),
            "divmod" => {
                arity(name, args, 2, 2)?;
                self.divmod_pair(a, b)
            }
            "pow" => self.power(args, kw),
            "chr" => {
                arity(name, args, 1, 1)?;
                self.index_integer(a)?
                    .to_u32()
                    .filter(|c| *c <= 0x10ffff)
                    .map(|c| V::str(pytext::one(c)))
                    .ok_or_else(|| value_error("chr() arg not in range(0x110000)"))
            }
            "ord" => {
                arity(name, args, 1, 1)?;
                match a.storage().obj() {
                    Some(Obj::Str(s)) if let Some(cp) = pytext::single(s) => Ok(V::int(cp as i64)),
                    Some(Obj::Bytes(t)) if t.len() == 1 => Ok(V::int(t[0] as i64)),
                    Some(Obj::ByteArray(t)) if t.borrow().len() == 1 => {
                        Ok(V::int(t.borrow()[0] as i64))
                    }
                    _ => Err(ty("ord() expected a character")),
                }
            }
            "id" => {
                arity(name, args, 1, 1)?;
                Ok(V::big(a.id().into()))
            }
            "hash" => {
                arity(name, args, 1, 1)?;
                self.hash_value(a).map(V::int)
            }
            "hex" | "bin" | "oct" => {
                arity(name, args, 1, 1)?;
                let n = self.index_integer(a)?;
                let (base, prefix) = match name {
                    "hex" => (16, "0x"),
                    "bin" => (2, "0b"),
                    _ => (8, "0o"),
                };
                Ok(V::str(format!(
                    "{}{prefix}{}",
                    if n.is_negative() { "-" } else { "" },
                    n.abs().to_str_radix(base)
                )))
            }
            "isinstance" => {
                arity(name, args, 2, 2)?;
                self.isinstance(a, b).map(V::bool)
            }
            "issubclass" => {
                arity(name, args, 2, 2)?;
                self.issubclass(a, b).map(V::bool)
            }
            "callable" => {
                arity(name, args, 1, 1)?;
                Ok(V::bool(self.is_callable(a)?))
            }
            "getattr" => {
                arity(name, args, 2, 3)?;
                match self.get_attr(a, b.attribute_name()?) {
                    Err(e) if e.is_err("AttributeError") && args.len() == 3 => Ok(args[2].clone()),
                    r => r,
                }
            }
            "hasattr" => {
                arity(name, args, 2, 2)?;
                self.has_attr(a, b.attribute_name()?).map(V::bool)
            }
            "setattr" => {
                arity(name, args, 3, 3)?;
                self.set_attr(a, b.attribute_name()?, &args[2])
            }
            "delattr" => {
                arity(name, args, 2, 2)?;
                self.del_attr(a, b.attribute_name()?)
            }
            "globals" | "locals" | "vars" | "dir" => {
                if name == "dir"
                    && args.len() == 1
                    && let Some(target) = a.proxy_value()?
                {
                    return self.builtin_call(name, &[target], kw);
                }
                arity(
                    name,
                    args,
                    0,
                    if matches!(name, "dir" | "vars") { 1 } else { 0 },
                )?;
                let current = self
                    .stack
                    .last()
                    .ok_or_else(|| err("RuntimeError", "missing native frame"))?
                    .env
                    .as_env();
                let d = if name == "globals" {
                    current.globals.clone()
                } else if args.is_empty() {
                    if matches!(
                        self.program.functions[current.code as usize].scope,
                        abi::Scope::Function | abi::Scope::Comprehension
                    ) {
                        self.locals_snapshot(current)?
                    } else {
                        current.vars.clone()
                    }
                } else if name == "dir" {
                    if a.is_user() && matches!(a.storage().obj(), Some(Obj::Module { .. })) {
                        let dict = self.get_attr(a, "__dict__")?;
                        if !dict.is_dict() {
                            return Err(ty("Module.__dict__ is not a dictionary"));
                        }
                        dict
                    } else {
                        a.attrs().unwrap_or_else(V::dict)
                    }
                } else {
                    self.get_optional(a, "__dict__")?
                        .ok_or_else(|| ty("vars() argument must have __dict__ attribute"))?
                };
                if name == "dir" {
                    let custom = if args.is_empty() {
                        None
                    } else if let Some(Obj::Module { attrs, .. }) = a.obj() {
                        attrs.attr("__dir__")
                    } else {
                        self.special(a, "__dir__")?
                    };
                    if let Some(m) = custom {
                        let xs = self.call0(&m)?;
                        let mut keys = self.collect_iter(&xs)?;
                        self.sort(&mut keys, &Kw::new())?;
                        return Ok(V::list(keys));
                    }
                    return self.default_dir(args.first(), &d, true);
                }
                Ok(d)
            }
            "__import__" | "__lazy_import__" => {
                self.dunder_import(args, kw, name == "__lazy_import__")
            }
            "exit" | "quit" => Err(Fault::make("SystemExit", V::NONE, args.to_vec())),
            _ => Err(unsupported(format!("unavailable builtin {name}"))),
        }
    }
    pub fn default_dir(&mut self, obj: Option<&V>, attrs: &V, sorted: bool) -> Py {
        if obj.is_some_and(|v| matches!(v.obj(),Some(Obj::Record{kind,..}) if kind=="traceback")) {
            return Ok(V::list(
                ["tb_frame", "tb_lasti", "tb_lineno", "tb_next"]
                    .map(V::str)
                    .to_vec(),
            ));
        }
        let mut keys = self.collect_iter(attrs)?;
        if let Some(a) = obj
            && !matches!(a.storage().obj(), Some(Obj::Module { .. }))
        {
            if matches!(a.storage().obj(), Some(Obj::Property(..))) {
                keys.push(V::str("__doc__"))
            }
            let function = if let Some(Obj::Bound(f, _)) = a.obj() {
                f
            } else {
                a
            };
            if matches!(function.obj(), Some(Obj::Member(..))) {
                keys.extend(["__name__", "__objclass__"].map(V::str));
            }
            if matches!(function.obj(), Some(Obj::Native(_))) {
                keys.extend(["__name__", "__qualname__", "__text_signature__"].map(V::str));
            }
            if let Some(Obj::Function(f)) = function.obj() {
                keys.extend(self.collect_iter(&f.metadata)?);
                keys.extend(self.collect_iter(&f.attrs.borrow().clone())?);
            }
            if let Some(Obj::Record { kind, .. }) = a.storage().obj() {
                if kind == "GenericAlias"
                    && let Some(origin) = a.storage().attrs().and_then(|ns| ns.attr("__origin__"))
                {
                    let names = self.builtin_call("dir", &[origin], &Kw::new())?;
                    keys.extend(self.collect_iter(&names)?);
                }
                let extra: &[&str] = match kind.as_str() {
                    "GenericAlias" => &[
                        "__parameters__",
                        "__origin__",
                        "__args__",
                        "__unpacked__",
                        "__typing_unpacked_tuple_args__",
                    ],
                    "UnionType" => &["__parameters__"],
                    "ParamSpec" => &["args", "kwargs"],
                    _ => &[],
                };
                keys.extend(extra.iter().map(|&s| V::str(s)));
            }
            let cls = if a.class_name().is_some() {
                a.clone()
            } else if a.is_user() {
                self.get_optional(a, "__class__")?.unwrap_or_default()
            } else {
                self.type_of(a)?
            };
            if let Some(Obj::Class(c)) = cls.obj() {
                let mro = c.mro.borrow().clone();
                for base in std::iter::once(&cls).chain(&mro) {
                    keys.extend(self.collect_iter(&self.reflected_attrs(base))?);
                }
            }
        }
        // object.__dir__ may include non-string keys. Only dir() requires
        // ordering them, which can run comparisons or raise TypeError.
        let mut names = HashSet::new();
        keys.retain(|v| v.text().is_none_or(|s| names.insert(s.to_owned())));
        if sorted {
            self.sort(&mut keys, &Kw::new())?;
        }
        Ok(V::list(keys))
    }
    pub fn sort(&mut self, xs: &mut [V], kw: &Kw) -> Py<()> {
        keywords("sort", kw, &["key", "reverse"])?;
        let reverse = match kw.get("reverse") {
            Some(v) => self.truth(v)?,
            None => false,
        };
        let key = kw.get("key").filter(|v| !v.is_none());
        let mut pairs = Vec::with_capacity(xs.len());
        for v in xs.iter() {
            let k = if let Some(f) = key {
                self.call1(f, v)?
            } else {
                v.clone()
            };
            pairs.push((k, v.clone()));
        }
        // Stable merge with fallible Python comparisons. No mutable list borrow
        // crosses __lt__ or key(), and failures cannot panic a Rust comparator.
        let mut tmp = pairs.clone();
        let mut width = 1;
        let n = xs.len();
        while width < n {
            for lo in (0..n).step_by(width * 2) {
                let mid = n.min(lo + width);
                let end = n.min(lo + width * 2);
                let (mut i, mut j) = (lo, mid);
                for slot in &mut tmp[lo..end] {
                    let right = if i == mid {
                        true
                    } else if j == end {
                        false
                    } else if reverse {
                        self.less(&pairs[i].0, &pairs[j].0)?
                    } else {
                        self.less(&pairs[j].0, &pairs[i].0)?
                    };
                    if right {
                        *slot = pairs[j].clone();
                        j += 1;
                    } else {
                        *slot = pairs[i].clone();
                        i += 1;
                    }
                }
            }
            std::mem::swap(&mut pairs, &mut tmp);
            width *= 2;
        }
        for (v, (_, x)) in xs.iter_mut().zip(pairs) {
            *v = x;
        }
        Ok(())
    }
}
