use super::binary::bytes_data;
use super::*;
use crate::buffer::ByteArray;

fn encode(data: &[u8]) -> String {
    // Avoid character classification of bytes >= 128 and the extra Unicode
    // whitespace controls 0x1c..0x1f when sharing the text algorithms.
    data.iter()
        .map(|&x| {
            if x >= 128 || (28..=31).contains(&x) {
                char::from_u32(0xe000 + u32::from(x)).unwrap()
            } else {
                x as char
            }
        })
        .collect()
}
fn convert(mutable: bool, x: V) -> Py {
    match x.obj() {
        Some(Obj::Str(text)) => Ok(V::binary_data(
            mutable,
            text.chars().map(|c| c as u8).collect(),
        )),
        Some(Obj::Tuple(items)) => Ok(V::tuple(
            items
                .iter()
                .map(|v| convert(mutable, v.clone()))
                .collect::<Py<_>>()?,
        )),
        Some(Obj::List(items)) => Ok(V::list(
            items
                .borrow()
                .iter()
                .map(|v| convert(mutable, v.clone()))
                .collect::<Py<_>>()?,
        )),
        _ => Ok(x),
    }
}
impl Vm {
    fn mapped_bytes(&mut self, value: &V) -> Py {
        Ok(V::str(encode(&self.buffer_bytes(value)?)))
    }
    fn join_bytes(&mut self, source: &V, separator: &V, mutable: bool) -> Py {
        // Buffer negotiation can mutate the list. Own each item while its
        // export is active, and fetch the next item only after the callback.
        let items = if matches!(source.obj(), Some(Obj::List(_) | Obj::Tuple(_))) {
            source.clone()
        } else {
            V::tuple(self.collect_iter(source)?)
        };
        let size = self.length(&items)?;
        let mut views = Vec::with_capacity(size);
        for i in 0..size {
            let item =
                match items.obj() {
                    Some(Obj::List(l)) => l.borrow().get(i).cloned().ok_or_else(|| {
                        err("RuntimeError", "sequence changed size during iteration")
                    })?,
                    Some(Obj::Tuple(t)) => t[i].clone(),
                    _ => unreachable!(),
                };
            if !item.is_buffer() && !self.custom_buffer(&item)? {
                return Err(ty(format!(
                    "sequence item {i}: expected a bytes-like object, {} found",
                    item.type_name()
                )));
            }
            let view = self.acquire_buffer(&item, 0)?;
            if let Some(Obj::Memory(m)) = view.obj() {
                m.check_flags(0)?;
            }
            views.push(view);
            if let Some(Obj::List(l)) = items.obj()
                && l.borrow().len() != size
            {
                return Err(err(
                    "RuntimeError",
                    "sequence changed size during iteration",
                ));
            }
        }
        let data = views.iter().map(bytes_data).collect::<Py<Vec<_>>>()?;
        Ok(V::binary_data(
            mutable,
            data.join(&bytes_data(separator)?[..]),
        ))
    }
    fn mutate_bytes(&mut self, b: &ByteArray, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        match n {
            "__alloc__" => {
                arity(n, args, 0, 0)?;
                let capacity = b.borrow().capacity();
                // Include the terminator in the Python-visible allocation.
                return Ok(V::int(if capacity == 0 {
                    0
                } else {
                    capacity as i64 + 1
                }));
            }
            "clear" => {
                arity(n, args, 0, 0)?;
                b.check_resize(!b.borrow().is_empty())?;
                b.take();
            }
            "copy" => {
                arity(n, args, 0, 0)?;
                return Ok(V::bytearray(b.borrow().clone()));
            }
            "reverse" => {
                arity(n, args, 0, 0)?;
                b.borrow_mut().reverse();
            }
            "take_bytes" => {
                arity(n, args, 0, 1)?;
                let count = args
                    .first()
                    .filter(|x| !x.is_none())
                    .map(|x| {
                        self.index_integer(x)?.to_i64().ok_or_else(|| {
                            index_error("cannot fit 'int' into an index-sized integer")
                        })
                    })
                    .transpose()?;
                let len = b.borrow().len() as i64;
                let count = count.unwrap_or(len);
                let take = if count < 0 { len + count } else { count };
                if !(0..=len).contains(&take) {
                    return Err(index_error(format!(
                        "can't take {take} bytes outside size {len}"
                    )));
                }
                b.check_resize(true)?;
                let mut bytes = b.borrow_mut();
                let result = if take == len {
                    std::mem::take(&mut *bytes)
                } else {
                    bytes.drain(..take as usize).collect()
                };
                return Ok(V::bytes(result));
            }
            "resize" => {
                arity(n, args, 1, 1)?;
                let len = usize::try_from(self.index(&args[0])?)
                    .map_err(|_| value_error("negative count"))?;
                let current = b.borrow().len();
                b.check_resize(len != current)?;
                let mut bytes = b.borrow_mut();
                bytes.py_reserve(len.saturating_sub(current))?;
                bytes.resize(len, 0);
            }
            "append" => {
                arity(n, args, 1, 1)?;
                let byte = self.byte(&args[0])?;
                b.check_resize(true)?;
                b.borrow_mut().push(byte);
            }
            "extend" => {
                arity(n, args, 1, 1)?;
                let source = &args[0];
                if source.text().is_some() {
                    return Err(ty("expected iterable of integers; got: 'str'"));
                }
                let at = b.borrow().len();
                let buffer = source.is_buffer() || self.custom_buffer(source)?;
                let bytes = if buffer {
                    self.buffer_bytes(source)?
                } else {
                    let it = self.iter(source).map_err(|e| {
                        if e.is_err("TypeError") {
                            ty(format!(
                                "can't extend bytearray with {}",
                                source.type_name()
                            ))
                        } else {
                            e
                        }
                    })?;
                    let mut data = Vec::with_capacity(if source.is_user() {
                        self.size_hint(source)?.min(65536)
                    } else {
                        0
                    });
                    while let Some(value) = self.next(&it)? {
                        data.push(self.byte(&value)?);
                    }
                    data
                };
                b.check_resize(!bytes.is_empty())?;
                let mut data = b.borrow_mut();
                let at = if buffer {
                    at.min(data.len())
                } else {
                    data.len()
                };
                data.splice(at..at, bytes);
            }
            "insert" => {
                arity(n, args, 2, 2)?;
                let index = self.index(&args[0])?;
                let byte = self.byte(&args[1])?;
                let len = b.borrow().len() as i64;
                let index = if index < 0 {
                    (index + len).max(0)
                } else {
                    index.min(len)
                };
                b.check_resize(true)?;
                b.borrow_mut().insert(index as usize, byte);
            }
            "remove" => {
                arity(n, args, 1, 1)?;
                let byte = self.byte(&args[0])?;
                let index = b
                    .borrow()
                    .iter()
                    .position(|v| *v == byte)
                    .ok_or_else(|| value_error("value not found in bytearray"))?;
                b.check_resize(true)?;
                b.borrow_mut().remove(index);
            }
            "pop" => {
                arity(n, args, 0, 1)?;
                let index = args
                    .first()
                    .map(|v| self.index(v))
                    .transpose()?
                    .unwrap_or(-1);
                let i = sequence::norm(index, b.borrow().len())
                    .ok_or_else(|| index_error("pop index out of range"))?;
                b.check_resize(true)?;
                return Ok(V::int(b.borrow_mut().remove(i) as i64));
            }
            _ => return Err(ty("invalid bytearray operation")),
        }
        ok()
    }
    pub fn hex_buffer(&mut self, b: &[u8], args: &[V], kw: &Kw) -> Py {
        let [sep, step] = named("hex", args, kw, ["sep", "bytes_per_sep"], 0)?;
        let sep = match sep {
            None => None,
            Some(x) => {
                if x.is_user() && self.length(x)? != 1 {
                    return Err(value_error("sep must be length 1"));
                }
                let bytes = if let Some(text) = x.text() {
                    text.as_bytes().to_vec()
                } else {
                    bytes_data(x)?
                };
                if bytes.len() != 1 || !bytes.is_ascii() {
                    return Err(value_error("sep must be an ASCII character of length 1"));
                }
                Some(char::from(bytes[0]))
            }
        };
        let step = step.map(|v| self.index(v)).transpose()?.unwrap_or(1);
        let k = step.unsigned_abs() as usize;
        let mut out = String::with_capacity(2 * b.len());
        const HEX: &[u8; 16] = b"0123456789abcdef";
        for (i, &byte) in b.iter().enumerate() {
            let pos = if step < 0 { i } else { b.len() - i };
            if let Some(c) = sep
                && i > 0
                && k != 0
                && pos.is_multiple_of(k)
            {
                out.push(c)
            }
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 15) as usize] as char);
        }
        Ok(V::str(out))
    }
    pub(super) fn bytes_method(&mut self, o: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        if let Some(Obj::ByteArray(data)) = o.obj()
            && matches!(
                n,
                "__alloc__"
                    | "copy"
                    | "clear"
                    | "pop"
                    | "remove"
                    | "reverse"
                    | "insert"
                    | "append"
                    | "extend"
                    | "resize"
                    | "take_bytes"
            )
        {
            return self.mutate_bytes(data, n, args, kw);
        }
        let mutable = matches!(o.obj(), Some(Obj::ByteArray(_)));
        if n == "join" {
            no_kw(n, kw)?;
            arity(n, args, 1, 1)?;
            return self.with_buffer(o, false, |vm, _| vm.join_bytes(&args[0], o, mutable));
        }
        if mutable
            && matches!(
                n,
                "hex" | "find" | "rfind" | "index" | "rindex" | "count" | "split" | "rsplit"
            )
        {
            return self.with_buffer(o, false, |vm, _| {
                vm.read_bytes_method(o, n, args, kw, mutable)
            });
        }
        self.read_bytes_method(o, n, args, kw, mutable)
    }
    fn read_bytes_method(&mut self, o: &V, n: &str, args: &[V], kw: &Kw, mutable: bool) -> Py {
        let b = bytes_data(o)?;
        let output = |buf| V::binary_data(mutable, buf);
        match n {
            "decode" => {
                let (enc, policy) = super::text::codec(args, kw)?;
                return self.decode_bytes(b, enc, policy);
            }
            "translate" => {
                arity(n, args, 1, 2)?;
                keywords(n, kw, &["delete"])?;
                if args.len() == 2 && kw.contains_key("delete") {
                    return Err(ty("duplicate argument delete"));
                }
                let table = if args[0].is_none() {
                    None
                } else {
                    let data = bytes_data(&args[0])?;
                    if data.len() != 256 {
                        return Err(value_error("translation table must be 256 characters long"));
                    }
                    Some(data)
                };
                let mut delete = [false; 256];
                if let Some(key) = args.get(1).or_else(|| kw.get("delete")) {
                    for byte in bytes_data(key)? {
                        delete[byte as usize] = true
                    }
                }
                let result = b
                    .into_iter()
                    .filter(|x| !delete[*x as usize])
                    .map(|x| table.as_ref().map_or(x, |t| t[x as usize]))
                    .collect();
                return Ok(output(result));
            }
            "hex" => return self.hex_buffer(&b, args, kw),
            "splitlines" => {
                let [keep] = named(n, args, kw, ["keepends"], 0)?;
                let keep = keep.map(|v| self.index(v)).transpose()?.unwrap_or(0) != 0;
                let (mut i, mut start) = (0, 0);
                let mut parts = vec![];
                while i < b.len() {
                    if matches!(b[i], b'\r' | b'\n') {
                        let end = i;
                        i += 1;
                        if b[end] == b'\r' && b.get(i) == Some(&b'\n') {
                            i += 1
                        }
                        parts.push(output(b[start..if keep { i } else { end }].to_vec()));
                        start = i;
                    } else {
                        i += 1
                    }
                }
                if start < i {
                    parts.push(output(b[start..].to_vec()))
                }
                return Ok(V::list(parts));
            }
            "isascii" => {
                no_kw(n, kw)?;
                arity(n, args, 0, 0)?;
                return Ok(V::bool(b.is_ascii()));
            }
            _ => {}
        }
        let mut argv = vec![];
        for (i, v) in args.iter().enumerate() {
            let argument = if i == 0 && matches!(n, "startswith" | "endswith") {
                if let Some(Obj::Tuple(items)) = v.storage().obj() {
                    arity(n, args, 1, 3)?;
                    no_kw(n, kw)?;
                    for item in items {
                        let mut single = args.to_vec();
                        single[0] = item.clone();
                        if matches!(item.storage().obj(), Some(Obj::Tuple(_))) {
                            return Err(ty("expected a bytes-like object"));
                        }
                        if self.bytes_method(o, n, &single, kw)?.identical(&V::TRUE) {
                            return Ok(V::TRUE);
                        }
                    }
                    return Ok(V::FALSE);
                }
                if !v.is_buffer() && !self.custom_buffer(v)? {
                    return Err(ty(format!(
                        "{n} first arg must be bytes or a tuple of bytes, not {}",
                        v.type_name()
                    )));
                }
                self.mapped_bytes(v)?
            } else if i == 0 && matches!(n, "count" | "find" | "rfind" | "index" | "rindex") {
                if v.is_buffer() || self.custom_buffer(v)? {
                    self.mapped_bytes(v)?
                } else {
                    V::str(encode(&[self.byte(v)?]))
                }
            } else if i == 0
                && matches!(n, "strip" | "lstrip" | "rstrip" | "split" | "rsplit")
                && v.is_none()
            {
                V::NONE
            } else if i == 0
                && matches!(
                    n,
                    "partition"
                        | "rpartition"
                        | "strip"
                        | "lstrip"
                        | "rstrip"
                        | "split"
                        | "rsplit"
                        | "removeprefix"
                        | "removesuffix"
                )
                || i < 2 && n == "replace"
                || i == 1 && matches!(n, "ljust" | "rjust" | "center")
            {
                self.mapped_bytes(v)?
            } else {
                v.clone()
            };
            argv.push(argument);
        }
        let mut kwargs = kw.clone();
        if matches!(n, "split" | "rsplit")
            && let Some(value) = kwargs.get_mut("sep")
            && !value.is_none()
        {
            *value = self.mapped_bytes(value)?
        }
        let text = IndexedText::from(Rc::<str>::from(encode(&b)));
        let result = self.text_method(&text, n, &argv, &kwargs)?;
        convert(mutable, result)
    }
}
