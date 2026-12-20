use super::*;

impl Vm {
    pub fn exception_repr(&mut self, f: &Fault) -> Py<String> {
        if let Some((message, children)) = &f.group {
            let args = f.arguments();
            // The exception sequence is immutable. The original .args tuple
            // can change, and only determines the outer display convention.
            let text = if let Some(saved) = &f.group_repr {
                saved.clone()
            } else if matches!(&args[..],[_,v] if matches!(v.storage().obj(),Some(Obj::List(_)))) {
                let Some(Obj::Tuple(items)) = children.obj() else {
                    unreachable!()
                };
                self.repr(&V::list(items.to_vec()))?
            } else {
                self.repr(children)?
            };
            return Ok(format!("{}({}, {})", f.name, self.repr(message)?, text));
        }
        let mut values = f
            .arguments()
            .iter()
            .map(|v| self.repr(v))
            .collect::<Py<Vec<_>>>()?;
        if matches!(
            f.name.as_str(),
            "ImportError" | "ImportCycleError" | "ModuleNotFoundError"
        ) || !f.class.is_none() && self.subtype(&f.class, &self.classes["ImportError"])
        {
            for key in ["name", "path"] {
                if let Some(value) = f.member(key) {
                    values.push(format!("{key}={}", self.repr(&value)?));
                }
            }
        }
        Ok(format!("{}({})", f.name, values.join(", ")))
    }
    pub fn exception_text(&mut self, x: &V) -> Py<String> {
        let f = x.fault().ok_or_else(|| ty("expected an exception"))?;
        let args = f.arguments();
        if self.subtype(&self.type_of(x)?, &self.classes["OSError"])
            && let (Some(code), Some(text)) =
                (f.members().attr("errno"), f.members().attr("strerror"))
        {
            let path = f.members().attr("filename").filter(|x| !x.is_none());
            let other = f.members().attr("filename2").filter(|x| !x.is_none());
            let mut out = format!("[Errno {}] {}", self.string(&code)?, self.string(&text)?);
            if let Some(path) = path {
                out.push_str(": ");
                out.push_str(&self.repr(&path)?);
                if let Some(other) = other {
                    out.push_str(" -> ");
                    out.push_str(&self.repr(&other)?);
                }
            }
            return Ok(out);
        }
        if x.is_err("SyntaxError")
            && let Some(msg) = f.members().attr("msg")
        {
            let mut message = self.string(&msg)?;
            let file = f.members().attr("filename").unwrap_or_default();
            let line = f.members().attr("lineno").unwrap_or_default();
            let mut location = Vec::new();
            if let Some(path) = file.text() {
                location.push(path.rsplit('/').next().unwrap_or(path).to_owned());
            }
            if line.storage().is_int() {
                location.push(format!("line {}", self.string(&line)?));
            }
            if !location.is_empty() {
                message.push_str(&format!(" ({})", location.join(", ")))
            }
            return Ok(message);
        }
        if let Some(s) = self.codec_error_text(x)? {
            return Ok(s);
        }
        if x.is_err("KeyError") && args.len() == 1 {
            return self.repr(&args[0]);
        }
        if let Some((text, children)) = &f.group {
            let n = self.length(children)?;
            return Ok(format!(
                "{} ({n} sub-exception{})",
                text.as_str()?,
                if n == 1 { "" } else { "s" }
            ));
        }
        match args.len() {
            0 => Ok(String::new()),
            1 => self.string(&args[0]),
            _ => self.repr(&V::tuple(args)),
        }
    }
    pub fn traceback(&mut self, e: &V) -> V {
        let Some(f) = e.fault() else { return V::NONE };
        let existing = f.traceback.borrow().clone();
        // Re-raising adds new frames in front of the exact traceback object
        // previously supplied via with_traceback or __traceback__.
        let (mut tb, start) = if existing.is_unbound() {
            (V::NONE, 0)
        } else {
            (existing, f.reflected.get())
        };
        let len = f.trace.borrow().len();
        if start == len {
            return tb;
        }
        for loc in f.trace.borrow_mut().iter_mut().skip(start) {
            let attrs = V::dict();
            attrs.put("tb_lineno", V::int(loc.line as i64));
            attrs.put("tb_next", tb);
            attrs.put(
                "filename",
                V::str(self.base.join(&loc.file).to_string_lossy()),
            );
            attrs.put("name", V::str(&loc.name));
            attrs.put("tb_lasti", V::int(loc.lasti));
            // Reuse the active reflection so traceback frames retain identity,
            // live locals, and generator suspension/clear rules.
            if let Some(depth) = self
                .stack
                .iter()
                .rev()
                .position(|frame| frame.id == loc.frame)
                && let Ok(frame) = self.frame_snapshot(depth)
            {
                loc.scope = frame;
            }
            if let Some(Obj::Env(env)) = loc.scope.obj() {
                // Keep the original scope until someone requests a traceback.
                // On first access replace it with a traceable frame snapshot.
                let info = &self.program.functions[env.code as usize];
                let code = self.code_object(env.code);
                let frame = V::dict();
                let line = loc
                    .stopped
                    .and_then(|i| info.positions.get(i as usize))
                    .map_or(loc.line, |span| span[0]);
                frame.put("f_lineno", V::int(i64::from(line)));
                frame.put(
                    "f_lasti",
                    V::int(loc.stopped.map_or(loc.lasti, |p| i64::from(p) * 2)),
                );
                frame.put("_frame_id", V::big(loc.frame.into()));
                frame.put("f_globals", env.globals.clone());
                frame.put("f_builtins", env.builtins.clone());
                frame.put(
                    "f_locals",
                    if info.scope == abi::Scope::Module {
                        env.globals.clone()
                    } else {
                        loc.scope.locals_proxy()
                    },
                );
                frame.put("f_back", V::NONE);
                frame.put("f_trace", V::NONE);
                frame.put("f_trace_lines", V::TRUE);
                frame.put("f_trace_opcodes", V::FALSE);
                frame.put("f_code", code);
                loc.scope = V::new(Obj::Record {
                    kind: "frame".into(),
                    attrs: frame,
                });
            }
            attrs.put("tb_frame", loc.scope.clone());
            tb = V::new(Obj::Record {
                kind: "traceback".into(),
                attrs,
            });
        }
        f.reflected.set(len);
        f.traceback.replace(tb.clone());
        tb
    }
    pub fn new_traceback(&mut self, args: &[V], kw: &Kw) -> Py {
        let [next, frame, lasti, lineno] = named(
            "traceback",
            args,
            kw,
            ["tb_next", "tb_frame", "tb_lasti", "tb_lineno"],
            4,
        )?;
        let (next, frame) = (next.unwrap(), frame.unwrap());
        if !next.is_none() && !matches!(next.obj(),Some(Obj::Record{kind,..}) if kind=="traceback")
        {
            return Err(ty("expected traceback or None"));
        }
        if !matches!(frame.obj(),Some(Obj::Record{kind,..}) if kind=="frame") {
            return Err(ty("expected frame"));
        }
        let attrs = V::dict();
        for (key, num) in [("tb_lasti", lasti.unwrap()), ("tb_lineno", lineno.unwrap())] {
            let value = i32::try_from(self.index(num)?)
                .map_err(|_| overflow("Python int too large to convert to C int"))?;
            attrs.put(key, V::int(i64::from(value)));
        }
        attrs.put("tb_frame", frame.clone());
        attrs.put("tb_next", next.clone());
        let code = self.get_attr(frame, "f_code")?;
        attrs.put("name", self.get_attr(&code, "co_name")?);
        attrs.put("filename", self.get_attr(&code, "co_filename")?);
        Ok(V::new(Obj::Record {
            kind: "traceback".into(),
            attrs,
        }))
    }
    pub fn link_traceback(&self, x: &V, key: &str, v: &V) -> Py {
        if key != "tb_next" {
            return Err(attr_error(x, key));
        }
        let mut cursor = v.clone();
        while !cursor.is_none() {
            if cursor.identical(x) {
                return Err(value_error("traceback loop detected"));
            }
            let Some(Obj::Record { kind, attrs }) = cursor.obj() else {
                return Err(ty("expected traceback object, got invalid type"));
            };
            if kind != "traceback" {
                return Err(ty("expected traceback object, got invalid type"));
            }
            cursor = attrs.attr("tb_next").unwrap_or_default()
        }
        x.attrs().unwrap().put("tb_next", v.clone());
        ok()
    }

    pub fn set_exception_attr(&mut self, x: &V, key: &str, v: &V) -> Py<bool> {
        let f = x.fault().ok_or_else(|| ty("expected exception"))?;
        match key {
            "args" => {
                let xs = self.collect_iter(v)?;
                f.args.replace(V::tuple(xs));
            }
            "__cause__" | "__context__" => {
                if !v.is_none() && v.fault().is_none() {
                    return Err(ty(format!(
                        "exception {} must be None or derive from BaseException",
                        key.trim_matches('_')
                    )));
                }
                if key == "__cause__" {
                    f.suppress.set(true);
                    f.cause.replace(v.clone());
                } else {
                    f.context.replace(v.clone());
                }
            }
            "__suppress_context__" => {
                if v.type_name() != "bool" {
                    return Err(ty("attribute value type must be bool"));
                }
                f.suppress.set(v.identical(&V::TRUE));
            }
            "__traceback__" => {
                let mut trace = vec![];
                let mut cursor = v.clone();
                let mut seen = HashSet::new();
                while !cursor.is_none() {
                    if !seen.insert(cursor.id()) {
                        return Err(value_error("traceback loop"));
                    }
                    if cursor.type_name() != "traceback" {
                        return Err(ty("__traceback__ must be a traceback or None"));
                    }
                    let attrs = cursor.attrs().unwrap();
                    trace.push(Location {
                        stopped: None,
                        scope: attrs.attr("tb_frame").unwrap_or_default(),
                        file: attrs.attr("filename").unwrap_or_default().as_str()?.into(),
                        name: attrs.attr("name").unwrap_or_default().as_str()?.into(),
                        line: attrs.attr("tb_lineno").unwrap_or_default().as_i64()? as u32,
                        lasti: attrs
                            .attr("tb_lasti")
                            .unwrap_or_else(|| V::int(-1))
                            .as_i64()?,
                        frame: 0,
                    });
                    cursor = attrs.attr("tb_next").unwrap_or_default();
                }
                trace.reverse();
                f.reflected.set(trace.len());
                f.trace.replace(trace);
                f.traceback.replace(v.clone());
            }
            "exceptions" | "message" if f.group.is_some() => return Err(attr_error(x, key)),
            _ => return Ok(false),
        }
        Ok(true)
    }
    pub fn exception_entry(&self, cls: &V, n: &str, receiver: Option<&V>) -> Option<V> {
        if !matches!(
            n,
            "__init__"
                | "__new__"
                | "__str__"
                | "__repr__"
                | "add_note"
                | "with_traceback"
                | "__setstate__"
        ) && !(matches!(n, "split" | "subgroup" | "derive")
            && self.subtype(cls, &self.classes["BaseExceptionGroup"]))
        {
            return None;
        }
        let method = self.native_descriptor(format!("@exception:{n}"));
        Some(
            if let Some(obj) = receiver
                && n != "__new__"
            {
                V::bound(method, obj.clone())
            } else {
                method
            },
        )
    }
    pub fn exception_method(&mut self, x: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        if n == "__new__" {
            if !self.subtype(x, &self.classes["BaseException"]) {
                return Err(ty("expected exception class"));
            }
            if self.subtype(x, &self.classes["UnicodeError"]) {
                return Ok(Fault::make(
                    x.class_name().unwrap(),
                    x.clone(),
                    args.to_vec(),
                ));
            }
            return self.new_exception(x, args);
        }
        let f = x.fault().ok_or_else(|| ty("expected an exception"))?;
        match n {
            "__init__" => {
                f.args.replace(V::tuple(args.to_vec()));
                if x.is_err("ImportError") {
                    for key in ["msg", "name", "path", "name_from"] {
                        f.members().remove(key);
                    }
                }
                f.init_payload(x);
                if self.subtype(&self.type_of(x)?, &self.classes["OSError"]) {
                    os_fields(x, args);
                }
                self.init_codec_error(x, args)?;
                self.syntax_fields(x, args)?;
                ok()
            }
            "__setstate__" => {
                arity(n, args, 1, 1)?;
                if !args[0].is_none() {
                    if !args[0].is_dict() {
                        return Err(ty("state is not a dictionary"));
                    }
                    for (key, value) in args[0].map()?.snapshot() {
                        let name = key.as_str()?;
                        if key.is_user() {
                            self.hash_value(&key)?;
                        }
                        self.set_attr(x, name, &value)?;
                    }
                }
                ok()
            }
            "__str__" => {
                arity(n, args, 0, 0)?;
                self.exception_text(x).map(V::str)
            }
            "__repr__" => {
                arity(n, args, 0, 0)?;
                self.exception_repr(f).map(V::str)
            }
            "add_note" => {
                arity(n, args, 1, 1)?;
                args[0].as_str()?;
                f.add_note(args[0].clone())?;
                ok()
            }
            "with_traceback" => {
                arity(n, args, 1, 1)?;
                self.set_exception_attr(x, "__traceback__", &args[0])?;
                Ok(x.clone())
            }
            "derive" | "split" | "subgroup" => {
                arity(n, args, 1, 1)?;
                self.group_method(x, n, &args[0])
            }
            _ => Err(attr_error(x, n)),
        }
    }
    fn syntax_fields(&mut self, ex: &V, args: &[V]) -> Py<()> {
        if !ex.is_err("SyntaxError") {
            return Ok(());
        }
        let fields = ex.fault().unwrap().members();
        fields.put("msg", args.first().cloned().unwrap_or_default());
        fields.put("print_file_and_line", V::NONE);
        let location = if let [_, source] = args {
            let data = self.collect_iter(source)?;
            let n = data.len();
            if n < 4 {
                return Err(ty(format!(
                    "function takes at least 4 arguments ({n} given)"
                )));
            }
            if n > 7 {
                return Err(ty(format!(
                    "function takes at most 7 arguments ({n} given)"
                )));
            }
            if n == 5 {
                return Err(ty(
                    "end_offset must be provided when end_lineno is provided",
                ));
            }
            data
        } else {
            Vec::new()
        };
        for (i, key) in [
            "filename",
            "lineno",
            "offset",
            "text",
            "end_lineno",
            "end_offset",
            "_metadata",
        ]
        .iter()
        .enumerate()
        {
            fields.put(key, location.get(i).cloned().unwrap_or_default())
        }
        Ok(())
    }
    pub fn new_exception(&mut self, cls: &V, args: &[V]) -> Py {
        let mut cls = cls.clone();
        let mut group = None;
        let mut group_repr = None;
        if self.subtype(&cls, &self.classes["BaseExceptionGroup"]) {
            if args.len() != 2 {
                return Err(ty(format!(
                    "BaseExceptionGroup.__new__() takes exactly 2 arguments ({} given)",
                    args.len()
                )));
            }
            if args[0].text().is_none() {
                let kind = if args[0].is_none() {
                    "None".into()
                } else {
                    args[0].type_name()
                };
                return Err(ty(format!(
                    "BaseExceptionGroup.__new__() argument 1 must be str, not {kind}"
                )));
            }
            if !matches!(args[1].storage().obj(), Some(Obj::List(_) | Obj::Tuple(_)))
                && !(args[1].is_user()
                    && self
                        .class_lookup(&self.type_of(&args[1])?, "__getitem__")
                        .is_some())
            {
                return Err(ty("second argument (exceptions) must be a sequence"));
            }
            if !matches!(args[1].storage().obj(), Some(Obj::List(_) | Obj::Tuple(_))) {
                group_repr = Some(self.repr(&args[1])?);
            }
            let errors = self.collect_iter(&args[1])?;
            if errors.is_empty() {
                return Err(value_error(
                    "second argument (exceptions) must be a non-empty sequence",
                ));
            }
            if let Some(index) = errors.iter().position(|e| e.fault().is_none()) {
                return Err(value_error(format!(
                    "Item {index} of second argument (exceptions) is not an exception"
                )));
            }
            let ordinary = errors.iter().all(|e| {
                self.type_of(e)
                    .is_ok_and(|c| self.subtype(&c, &self.classes["Exception"]))
            });
            if ordinary && cls.identical(&self.classes["BaseExceptionGroup"]) {
                cls = self.classes["ExceptionGroup"].clone()
            }
            if !ordinary && self.subtype(&cls, &self.classes["Exception"]) {
                if cls.identical(&self.classes["ExceptionGroup"]) {
                    return Err(ty("Cannot nest BaseExceptions in an ExceptionGroup"));
                }
                return Err(ty(format!(
                    "Cannot nest BaseExceptions in '{}'",
                    cls.class_name().unwrap()
                )));
            }
            group = Some((args[0].clone(), V::tuple(errors)));
        }
        let is_os = self.subtype(&cls, &self.classes["OSError"]);
        if cls.identical(&self.classes["OSError"])
            && (2..=5).contains(&args.len())
            && let Some(code) = args[0].storage().integer().and_then(|n| n.to_i32())
        {
            cls = self.classes[os_class(code)].clone();
        }
        let ex = Fault::build(
            cls.class_name().unwrap(),
            cls.clone(),
            args.to_vec(),
            group,
            group_repr,
        );
        if self.class_lookup(&cls, "__init__").is_none() {
            if is_os {
                os_fields(&ex, args);
            }
            self.init_codec_error(&ex, args)?;
            self.syntax_fields(&ex, args)?;
        }
        Ok(ex)
    }
}
