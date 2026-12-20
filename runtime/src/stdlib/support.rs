use super::*;
use methods::binary::bytes_data;
impl Vm {
    pub fn utility_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        match n {
            _ if n.starts_with("atexit.") => self.atexit_call(n, args, kw),
            "_itertools.tee" => self.tee(args, kw),
            "_itertools.from_iterable" => self.chain_from_iterable(args, kw),
            "_functools.cmp_to_key" => {
                let [cmp] = named("cmp_to_key", args, kw, ["mycmp"], 1)?;
                let attrs = V::dict();
                attrs.put("_cmp", cmp.unwrap().clone());
                attrs.put("obj", V::NONE);
                attrs.put("__text_signature__", V::str("(obj)"));
                Ok(V::new(Obj::Record {
                    kind: "KeyWrapper".into(),
                    attrs,
                }))
            }
            "_functools.partial" => {
                arity(n, args, 1, usize::MAX)?;
                if self
                    .builtin_call("callable", &args[..1], &Kw::new())?
                    .identical(&V::FALSE)
                {
                    return Err(ty("the first argument must be callable"));
                }
                if args[1..]
                    .last()
                    .is_some_and(|v| v.identical(&self.placeholder))
                {
                    return Err(ty("trailing Placeholders are not allowed"));
                }
                if kw.values().any(|v| v.identical(&self.placeholder)) {
                    return Err(ty("Placeholder cannot be passed as a keyword argument"));
                }
                let mut target = args[0].clone();
                let mut positional = Vec::new();
                let mut keywords = Kw::new();
                let mut supplied = args[1..].iter();
                if let Some(Obj::Partial(state)) = args[0].storage().obj()
                    && state.borrow().attrs.map()?.len() == 0
                {
                    let value::PartialData {
                        func,
                        args: old,
                        keywords: params,
                        ..
                    } = state.borrow().clone();
                    target = func.clone();
                    keywords = params.kw()?;
                    if let Some(Obj::Tuple(xs)) = old.obj() {
                        for value in xs {
                            let value = if value.identical(&self.placeholder) {
                                supplied.next().unwrap_or(value)
                            } else {
                                value
                            };
                            positional.push(value.clone());
                        }
                    }
                }
                positional.extend(supplied.cloned());
                keywords.extend(kw.clone());
                Ok(V::new(Obj::Partial(RefCell::new(value::PartialData {
                    func: target,
                    args: V::tuple(positional),
                    keywords: V::from_kwargs(&keywords),
                    attrs: V::dict(),
                }))))
            }
            "_functools.reduce" => {
                arity(n, args, 2, 3)?;
                keywords(n, kw, &["initial"])?;
                if args.len() == 3 && kw.contains_key("initial") {
                    return Err(ty("multiple values for initial"));
                }
                let it = self.iter(&args[1])?;
                let mut v = if let Some(x) = args.get(2).or_else(|| kw.get("initial")) {
                    x.clone()
                } else {
                    self.next(&it)?
                        .ok_or_else(|| ty("reduce() of empty iterable with no initial value"))?
                };
                while let Some(x) = self.next(&it)? {
                    v = self.call(&args[0], &[v, x], &Kw::new())?;
                }
                Ok(v)
            }
            "dict.fromkeys" | "frozendict.fromkeys" => {
                arity(n, args, 1, 2)?;
                no_kw(n, kw)?;
                let d = V::new(Obj::Dict(Box::default(), n.starts_with("frozen")));
                let it = self.iter(&args[0])?;
                while let Some(k) = self.next(&it)? {
                    self.put_item(&d, &k, args.get(1).unwrap_or(&V::NONE))?;
                }
                Ok(d)
            }
            "int.from_bytes" => {
                arity(n, args, 0, 2)?;
                let [source, order, signed] =
                    named(n, args, kw, ["bytes", "byteorder", "signed"], 1)?;
                let order = order.map(V::as_str).transpose()?.unwrap_or("big");
                let signed = signed.map(|x| self.truth(x)).transpose()?.unwrap_or(false);
                if !matches!(order, "little" | "big") {
                    return Err(value_error("byteorder must be either 'little' or 'big'"));
                }
                let source = source.unwrap();
                let data = if let Some(x) = self.bytes_protocol(source)? {
                    bytes_data(&x)?
                } else if source.text().is_some() {
                    return Err(ty("cannot convert 'str' object to bytes"));
                } else {
                    self.collect_bytes(source)?
                };
                let plus = num_bigint::Sign::Plus;
                Ok(V::big(match (order, signed) {
                    ("big", true) => BigInt::from_signed_bytes_be(&data),
                    ("big", false) => BigInt::from_bytes_be(plus, &data),
                    ("little", true) => BigInt::from_signed_bytes_le(&data),
                    ("little", false) => BigInt::from_bytes_le(plus, &data),
                    _ => return Err(value_error("byteorder must be either 'little' or 'big'")),
                }))
            }
            "memoryview._from_flags" => {
                arity(n, args, 2, 2)?;
                no_kw(n, kw)?;
                let flags = self.buffer_flags(&args[1])?;
                let view = self.acquire_buffer(&args[0], flags)?;
                if let Some(Obj::Memory(m)) = view.obj() {
                    m.check_flags(flags)?
                }
                Ok(view)
            }
            "bytes.fromhex" | "bytearray.fromhex" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let source = &args[0];
                let data = if let Some(s) = source.text() {
                    s.as_bytes().to_vec()
                } else if source.is_buffer() || self.custom_buffer(source)? {
                    self.buffer_bytes(source)?
                } else {
                    return Err(ty(format!(
                        "fromhex() argument must be str or bytes-like, not {}",
                        source.type_name()
                    )));
                };
                let mut buffer = vec![];
                let mut high = None;
                for (i, c) in data.into_iter().enumerate() {
                    if high.is_none() && (c.is_ascii_whitespace() || c == 11) {
                        continue;
                    }
                    let cur = (c as char).to_digit(16).ok_or_else(|| {
                        value_error(format!(
                            "non-hexadecimal number found in fromhex() arg at position {i}"
                        ))
                    })? as u8;
                    if let Some(h) = high.take() {
                        buffer.push(h * 16 + cur)
                    } else {
                        high = Some(cur)
                    }
                }
                if high.is_some() {
                    return Err(value_error(
                        "fromhex() arg must contain an even number of hexadecimal digits",
                    ));
                }
                Ok(V::binary_data(n == "bytearray.fromhex", buffer))
            }
            "bytes.maketrans" | "bytearray.maketrans" => {
                arity(n, args, 2, 2)?;
                no_kw(n, kw)?;
                let from = bytes_data(&args[0])?;
                let to = bytes_data(&args[1])?;
                if from.len() != to.len() {
                    return Err(value_error("maketrans arguments must have same length"));
                }
                let mut table: Vec<u8> = (0..=255).collect();
                for (a, b) in from.into_iter().zip(to) {
                    table[a as usize] = b
                }
                Ok(V::bytes(table))
            }
            "str.maketrans" => {
                arity(n, args, 1, 3)?;
                let table = V::dict();
                if args.len() == 1 {
                    for (k, v) in args[0].map()?.snapshot() {
                        let i = if let Some(s) = k.text() {
                            if pytext::single(s).is_none() {
                                return Err(value_error("string keys must be of length 1"));
                            }
                            V::int(pytext::single(s).unwrap() as i64)
                        } else if k.is_int() {
                            k
                        } else {
                            return Err(ty("keys must be strings or integers"));
                        };
                        self.put_item(&table, &i, &v)?;
                    }
                } else {
                    let a = args[0].as_str()?;
                    let b = args[1].as_str()?;
                    if pytext::len(a) != pytext::len(b) {
                        return Err(value_error(
                            "the first two maketrans arguments must have equal length",
                        ));
                    }
                    for (x, y) in pytext::points(a).zip(pytext::points(b)) {
                        self.put_item(&table, &V::int(x as i64), &V::int(y as i64))?;
                    }
                    if let Some(remove) = args.get(2) {
                        for x in pytext::points(remove.as_str()?) {
                            self.put_item(&table, &V::int(x as i64), &V::NONE)?;
                        }
                    }
                }
                Ok(table)
            }
            "float.__getformat__" => {
                no_kw(n, kw)?;
                arity(n, args, 1, 1)?;
                if !matches!(args[0].as_str()?, "float" | "double") {
                    return Err(value_error(
                        "__getformat__() argument 1 must be 'double' or 'float'",
                    ));
                }
                Ok(V::str(if cfg!(target_endian = "little") {
                    "IEEE, little-endian"
                } else {
                    "IEEE, big-endian"
                }))
            }
            "float.from_number" | "complex.from_number" => {
                no_kw(n, kw)?;
                arity(n, args, 1, 1)?;
                if n == "float.from_number" {
                    return if args[0].is_float() {
                        Ok(args[0].clone())
                    } else {
                        self.real(&args[0]).map(V::float)
                    };
                }
                if args[0].text().is_some() {
                    return Err(ty("must be a number, not str"));
                }
                self.make_complex(args, kw)
            }
            "float.fromhex" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                self.float_from_hex(args[0].as_str()?)
            }
            "_array.address" => {
                arity(n, args, 1, 1)?;
                no_kw(n, kw)?;
                let Some(Obj::ByteArray(storage)) = args[0].obj() else {
                    return Err(ty("expected bytearray"));
                };
                let data = storage.borrow();
                Ok(V::big(
                    if data.is_empty() {
                        0
                    } else {
                        data.as_ptr() as usize
                    }
                    .into(),
                ))
            }
            "_array.pack" | "_array.unpack" => {
                arity(n, args, 2, 2)?;
                let item = buffer::format::Item::array(args[0].as_str()?)?;
                if n == "_array.unpack" {
                    let data = bytes_data(&args[1])?;
                    if data.len() % item.width != 0 {
                        return Err(value_error("bytes length not a multiple of item size"));
                    }
                    return Ok(V::list(
                        data.chunks_exact(item.width)
                            .map(|b| item.read(b))
                            .collect::<Py<_>>()?,
                    ));
                }
                let mut data = vec![];
                for v in self.collect_iter(&args[1])? {
                    let encoded = item.encode(self, &v).map_err(|e| {
                        if e.is_err("ValueError") {
                            overflow("integer out of range for array type")
                        } else {
                            e
                        }
                    })?;
                    data.extend(encoded);
                }
                Ok(V::bytes(data))
            }
            _ => Err(unsupported(n)),
        }
    }
}
