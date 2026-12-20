//! Frames expose native source locations and live lexical environments.
use super::*;
mod warnings;
impl Vm {
    fn inline_frame(&self, frame: &core::StackEntry) -> bool {
        let code = &self.program.functions[frame.code as usize];
        code.scope == abi::Scope::Comprehension && !code.generator
    }
    pub fn visible_frame(&mut self, depth: usize) -> Py {
        let native = self
            .stack
            .iter()
            .rev()
            .enumerate()
            .filter(|(_, f)| !self.inline_frame(f))
            .nth(depth)
            .map(|(i, _)| i)
            .ok_or_else(|| value_error("call stack is not deep enough"))?;
        self.frame_snapshot(native)
    }
    pub fn frame_attributes() -> V {
        let attrs = V::dict();
        for key in [
            "f_back",
            "f_lasti",
            "f_lineno",
            "f_trace",
            "f_builtins",
            "f_globals",
            "f_locals",
            "f_code",
            "_frame_id",
        ] {
            attrs.put(key, V::NONE);
        }
        attrs.put("f_trace_lines", V::TRUE);
        attrs.put("f_trace_opcodes", V::FALSE);
        attrs
    }
    pub fn frame_snapshot(&mut self, depth: usize) -> Py {
        let Some(idx) = self.stack.len().checked_sub(depth.saturating_add(1)) else {
            return Err(value_error("call stack is not deep enough"));
        };
        let frame = &self.stack[idx];
        if !frame.reflected.is_none() {
            return Ok(frame.reflected.clone());
        }
        let env = frame.env.as_env();
        let attrs = self.frame_template.copy_namespace()?;
        if !frame.owner.is_none() {
            attrs.put("_generator", gc::weak::frame_owner(&frame.owner));
        }
        attrs.put("_frame_id", V::big(frame.id.into()));
        attrs.put("f_builtins", env.builtins.clone());
        attrs.put("f_globals", env.globals.clone());
        let code = match frame.fun.obj() {
            Some(Obj::Function(f)) if f.code.get() == frame.code => f.metadata.attr("__code__"),
            _ => None,
        }
        .unwrap_or_else(|| self.code_object(frame.code));
        attrs.put("f_code", code);
        let info = &self.program.functions[frame.code as usize];
        if !matches!(info.scope, abi::Scope::Function | abi::Scope::Comprehension) {
            attrs.put("f_locals", env.vars.clone())
        }
        let frame = V::new(Obj::Record {
            kind: "frame".into(),
            attrs,
        });
        self.stack[idx].reflected = frame.clone();
        Ok(frame)
    }
    // Inspecting one frame does not force construction of every older
    // frame. A frame retained across return still needs a stable back link.
    pub fn previous_frame(&mut self, before: usize) -> Py {
        if let Some(idx) = self.stack[..before]
            .iter()
            .rposition(|s| !self.inline_frame(s))
        {
            return self.frame_snapshot(self.stack.len() - 1 - idx);
        }
        ok()
    }
    pub fn active_frame_attr(&mut self, obj: &V, n: &str) -> Py<Option<V>> {
        if n == "f_back"
            && let Some(idx) = self.stack.iter().rposition(|s| s.reflected.identical(obj))
        {
            return self.previous_frame(idx).map(Some);
        }
        if n == "f_generator" {
            let owner = obj
                .attrs()
                .and_then(|a| a.attr("_generator"))
                .and_then(|v| match v.obj() {
                    Some(Obj::WeakRef(r)) => r.upgrade(),
                    _ => None,
                });
            return Ok(Some(owner.unwrap_or_default()));
        }
        if n == "clear" {
            return Ok(Some(V::bound(
                V::native("_inspect._clear_frame"),
                obj.clone(),
            )));
        }
        if !matches!(n, "f_lineno" | "f_lasti" | "f_locals") {
            return Ok(None);
        }
        let Some(frame) = self.stack.iter().rev().find(|s| s.reflected.identical(obj)) else {
            return Ok(None);
        };
        let info = &self.program.functions[frame.code as usize];
        Ok(Some(match n {
            "f_lineno" => V::int(info.positions[frame.position as usize][0].into()),
            "f_lasti" => V::int(i64::from(frame.position) * 2),
            _ if matches!(info.scope, abi::Scope::Function | abi::Scope::Comprehension) => {
                frame.env.locals_proxy()
            }
            _ => frame.env.as_env().vars.clone(),
        }))
    }

    pub fn clear_frame(&mut self, obj: &V) -> Py {
        let Some(Obj::Record { kind, attrs }) = obj.obj() else {
            return Err(ty("expected a frame"));
        };
        if kind != "frame" {
            return Err(ty("expected a frame"));
        }
        if self.stack.iter().any(|s| s.reflected.identical(obj)) {
            return Err(err("RuntimeError", "cannot clear an executing frame"));
        }
        if attrs
            .attr("_suspended")
            .is_some_and(|v| v.identical(&V::TRUE))
        {
            return Err(err("RuntimeError", "cannot clear a suspended frame"));
        }
        if let Some(link) = attrs.attr("_generator")
            && let Some(Obj::WeakRef(r)) = link.obj()
            && let Some(owner) = r.upgrade()
            && let Some(Obj::Generator(g)) = owner.obj()
            && !g.started.get()
            && g.state.take().is_some()
        {
            if g.coroutine && !g.finalized.replace(true) {
                self.warn_unawaited(&owner)
            }
            attrs.remove("_generator");
        }
        attrs.put("f_locals", V::dict());
        attrs.put("f_trace", V::NONE);
        ok()
    }

    pub(super) fn system_info(&mut self, attrs: &V) -> Py {
        let records = self.import("_osrecords")?;
        let factory = self.get_attr(&records, "_system_record")?;
        let mut record = |name: &str, fields: &str, values: Vec<V>, extra: &str| -> Py {
            let result = self.call(
                &factory,
                &[
                    V::str(name),
                    V::str(fields),
                    V::tuple(values),
                    V::str(extra),
                ],
                &Kw::new(),
            )?;
            if let Some(Obj::Class(c)) = self.type_of(&result)?.obj() {
                c.immutable.set(true);
            }
            attrs.put(name, result.clone());
            Ok(result)
        };
        record(
            "flags",
            "debug inspect interactive optimize dont_write_bytecode no_user_site no_site ignore_environment verbose bytes_warning quiet hash_randomization isolated dev_mode utf8_mode warn_default_encoding safe_path int_max_str_digits",
            vec![
                V::int(0),
                V::int(0),
                V::int(0),
                V::int(0),
                V::int(1),
                V::int(1),
                V::int(1),
                V::int(0),
                V::int(0),
                V::int(0),
                V::int(0),
                V::int(0),
                V::int(0),
                V::FALSE,
                V::int(1),
                V::int(0),
                V::FALSE,
                V::int(4300),
                V::int(0),
                V::int(0),
                V::int(0),
                V::int(0),
            ],
            "gil thread_inherit_context context_aware_warnings lazy_imports",
        )?;
        record(
            "hash_info",
            "width modulus inf nan imag algorithm hash_bits seed_bits cutoff",
            vec![
                V::int(64),
                V::int((1i64 << 61) - 1),
                V::int(314159),
                V::int(0),
                V::int(1000003),
                V::str("pyaot"),
                V::int(64),
                V::int(0),
                V::int(0),
            ],
            "",
        )?;
        record(
            "float_info",
            "max max_exp max_10_exp min min_exp min_10_exp dig mant_dig epsilon radix rounds",
            vec![
                V::float(f64::MAX),
                V::int(1024),
                V::int(308),
                V::float(f64::MIN_POSITIVE),
                V::int(-1021),
                V::int(-307),
                V::int(15),
                V::int(53),
                V::float(f64::EPSILON),
                V::int(2),
                V::int(1),
            ],
            "",
        )?;
        record(
            "int_info",
            "bits_per_digit sizeof_digit default_max_str_digits str_digits_check_threshold",
            vec![V::int(30), V::int(4), V::int(4300), V::int(640)],
            "",
        )?;
        record(
            "thread_info",
            "name lock version",
            vec![V::str("pthread"), V::NONE, V::NONE],
            "",
        )?;
        record(
            "version_info",
            "major minor micro releaselevel serial",
            vec![V::int(3), V::int(15), V::int(3), V::str("final"), V::int(0)],
            "",
        )
    }
}

impl Vm {
    pub fn audit(&mut self, event: &str, args: &[V]) -> Py {
        if !self.audit_hooks.is_empty() {
            let input = [V::str(event), V::tuple(args.to_vec())];
            for hook in self.audit_hooks.clone() {
                self.call(&hook, &input, &Kw::new())?;
            }
        }
        ok()
    }
}

impl Vm {
    // Shallow size of an object in this implementation. CPython-specific
    // Unicode layouts, freelists and object headers do not apply here.
    pub fn get_sizeof(&mut self, args: &[V], kw: &Kw) -> Py {
        arity("getsizeof", args, 1, 2)?;
        no_kw("getsizeof", kw)?;
        let x = &args[0];
        if let Some(user) = self.special(x, "__sizeof__")? {
            let result = match self.call0(&user) {
                Err(e) if e.is_err("TypeError") && args.len() == 2 => return Ok(args[1].clone()),
                v => v?,
            };
            let width = self.index(&result)?;
            if width < 0 {
                return Err(value_error("__sizeof__() should return >= 0"));
            }
            return Ok(V::int(width));
        }
        Ok(Self::native_size(x))
    }
    pub fn native_size(x: &V) -> V {
        V::int(Self::native_size_bytes(x) as i64)
    }
    pub fn native_size_bytes(x: &V) -> usize {
        use std::mem::size_of_val;
        let header = if x.is_heap() {
            size_of::<Obj>() + 2 * size_of::<usize>()
        } else {
            size_of::<V>()
        };
        let extra = match x.obj() {
            Some(Obj::Str(s)) => s.len() + 2 * size_of::<usize>(),
            Some(Obj::Bytes(s)) => s.len() + 2 * size_of::<usize>(),
            Some(Obj::ByteArray(s)) => s.borrow().capacity(),
            Some(Obj::Tuple(v)) => v.capacity() * size_of::<V>(),
            Some(Obj::List(v)) => v.borrow().capacity() * size_of::<V>(),
            Some(Obj::Class(c)) => size_of_val(c.as_ref()),
            Some(Obj::File(f)) => size_of_val(f.as_ref()),
            Some(Obj::Future(f)) => size_of_val(f.as_ref()),
            Some(Obj::Exception(e)) => size_of_val(e.as_ref()),
            Some(Obj::Generator(g)) => size_of_val(g.as_ref()),
            Some(Obj::Range(r)) => size_of_val(r.as_ref()),
            Some(Obj::Iter(i)) => size_of_val(i.as_ref()),
            Some(Obj::Dict(m, _) | Obj::Set(m, _)) => {
                size_of::<Map>() + m.pairs.borrow().capacity() * size_of::<(Key, V, V)>()
            }
            Some(Obj::Big(i)) => i.bits().div_ceil(64) as usize * 8,
            _ => 0,
        };
        header + extra
    }
}

impl Vm {
    pub fn breakpoint_hook(&mut self, args: &[V], kw: &Kw) -> Py {
        let target = std::env::var("PYTHONBREAKPOINT").unwrap_or_default();
        if target == "0" {
            return ok();
        }
        let path = if target.is_empty() {
            "pdb.set_trace"
        } else {
            &target
        };
        let (module, attr) = path.rsplit_once('.').unwrap_or(("builtins", path));
        let reference = self.import(module).and_then(|m| self.get_attr(&m, attr));
        match reference {
            Ok(hook) => self.call(&hook, args, kw),
            Err(e)
                if e.is_err("ImportError")
                    || e.is_err("AttributeError")
                    || e.is_err("ValueError") =>
            {
                self.warn(
                    "RuntimeWarning",
                    &format!("Ignoring unimportable $PYTHONBREAKPOINT: \"{path}\""),
                    1,
                )
            }
            Err(e) => Err(e),
        }
    }
}

impl Vm {
    pub(super) fn display_value(&mut self, value: &V) -> Py {
        if value.is_none() {
            return ok();
        }
        // Clear the previous result before calling a potentially reentrant
        // __repr__. Restore the new result only if the display succeeds.
        self.builtins.put("_", V::NONE);
        let out = self.sys_stream("stdout", &self.stdout)?;
        let repr = self.repr(value)?;
        if let Err(e) = self.call_method(&out, "write", &[V::str(&repr)]) {
            if !e.is_err("UnicodeEncodeError") {
                return Err(e);
            }
            let encoding = self.get_attr(&out, "encoding")?;
            let encoded = codec::encode(&repr, encoding.as_str()?, "backslashreplace")?;
            if let Some(buffer) = self.get_optional(&out, "buffer")? {
                self.call_method(&buffer, "write", &[V::bytes(encoded)])?;
            } else {
                let escaped = codec::decode(&encoded, encoding.as_str()?, "strict")?;
                self.call_method(&out, "write", &[V::str(escaped)])?;
            }
        }
        self.call_method(&out, "write", &[V::str("\n")])?;
        self.builtins.put("_", value.clone());
        ok()
    }
}
