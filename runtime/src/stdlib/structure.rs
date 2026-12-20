//! Native scalar codecs, with cross-platform standard layouts for = < > !.
//! Repetition is represented as a count to avoid expanding untrusted formats.
use super::*;
use crate::buffer::format::Item;
use crate::methods::binary::bytes_data;

fn problem(msg: &str) -> V {
    err("error", msg)
}
fn too_large() -> V {
    problem("total struct size too long")
}
struct Field {
    item: Item,
    count: usize,
    offset: usize,
}
struct Layout {
    fields: Vec<Field>,
    size: usize,
    arguments: usize,
}

impl Layout {
    fn parse(format: &V) -> Py<Self> {
        let raw = match format.storage().obj() {
            Some(Obj::Bytes(b)) => b.as_ref(),
            Some(Obj::Str(s)) => s.as_bytes(),
            _ => return Err(ty("Struct() argument 1 must be a str or bytes object")),
        };
        if !raw.is_ascii() {
            return Err(value_error("non-ASCII character in struct format"));
        }
        if raw.contains(&0) {
            return Err(problem("embedded null character"));
        }
        let mut bytes = raw.iter().copied().peekable();
        let prefix = bytes.next_if(|b| b"@=<>!".contains(b)).unwrap_or(b'@');
        let native = prefix == b'@';
        let big = matches!(prefix, b'>' | b'!');
        let mut fields = vec![];
        let mut size = 0usize;
        let mut arguments = 0usize;
        while let Some(mut code) = bytes.next() {
            if code.is_ascii_whitespace() {
                continue;
            }
            let mut count = 1;
            if code.is_ascii_digit() {
                count = usize::from(code - b'0');
                loop {
                    code = bytes
                        .next()
                        .ok_or_else(|| problem("repeat count given without format specifier"))?;
                    if !code.is_ascii_digit() {
                        break;
                    }
                    count = count
                        .checked_mul(10)
                        .and_then(|n| n.checked_add(usize::from(code - b'0')))
                        .ok_or_else(too_large)?;
                }
            }
            if code == b'Z' {
                code = match bytes.next() {
                    Some(b'f') => b'F',
                    Some(b'd') => b'D',
                    _ => return Err(problem("bad char in struct format")),
                };
            }
            let item =
                Item::new(code, native, big).ok_or_else(|| problem("bad char in struct format"))?;
            if native {
                size = size
                    .checked_next_multiple_of(item.alignment())
                    .ok_or_else(too_large)?
            }
            let offset = size;
            size = count
                .checked_mul(item.width)
                .and_then(|n| size.checked_add(n))
                .filter(|n| *n <= isize::MAX as usize)
                .ok_or_else(too_large)?;
            if code != b'x' {
                let slots = if matches!(code, b'p' | b's') {
                    1
                } else {
                    count
                };
                arguments = arguments.checked_add(slots).ok_or_else(too_large)?;
                fields.push(Field {
                    item,
                    count,
                    offset,
                });
            }
        }
        Ok(Self {
            fields,
            size,
            arguments,
        })
    }
    fn pack(&self, cx: &mut Vm, values: &[V]) -> Py<Vec<u8>> {
        if values.len() != self.arguments {
            return Err(problem(&format!(
                "pack expected {} items for packing (got {})",
                self.arguments,
                values.len()
            )));
        }
        let mut out = vec![];
        out.py_reserve_exact(self.size)?;
        out.resize(self.size, 0);
        let mut values = values.iter();
        for field in &self.fields {
            let Field {
                item,
                count,
                offset,
            } = *field;
            if matches!(item.code, b's' | b'p') {
                let value = values.next().unwrap();
                if !matches!(
                    value.storage().obj(),
                    Some(Obj::Bytes(_) | Obj::ByteArray(_))
                ) {
                    return Err(problem("argument for 's' or 'p' must be a bytes object"));
                }
                let bytes = bytes_data(value)?;
                if count == 0 {
                    continue;
                }
                let prefix = usize::from(item.code == b'p');
                let len = bytes.len().min(count - prefix);
                if prefix == 1 {
                    out[offset] = len.min(255) as u8
                }
                out[offset + prefix..offset + prefix + len].copy_from_slice(&bytes[..len]);
            } else {
                for i in 0..count {
                    let value = values.next().unwrap();
                    let data = item.encode(cx, value).map_err(|e| {
                        if e.is_err("TypeError") || e.is_err("ValueError") {
                            problem(&format!(
                                "invalid argument for '{}' format",
                                item.code as char
                            ))
                        } else {
                            e
                        }
                    })?;
                    let pos = offset + i * item.width;
                    out[pos..pos + item.width].copy_from_slice(&data);
                }
            }
        }
        Ok(out)
    }
    fn unpack(&self, input: &[u8]) -> Py {
        if input.len() != self.size {
            return Err(problem(&format!(
                "unpack requires a buffer of {} bytes",
                self.size
            )));
        }
        let mut result = vec![];
        result.py_reserve_exact(self.arguments)?;
        for field in &self.fields {
            let Field {
                item,
                count,
                offset,
            } = *field;
            let slice = &input[offset..offset + count * item.width];
            match item.code {
                b'p' => {
                    let data = if count == 0 {
                        &[][..]
                    } else {
                        &slice[1..1 + usize::from(slice[0]).min(count - 1)]
                    };
                    result.push(V::bytes(data.to_vec()));
                }
                b's' => result.push(V::bytes(slice.to_vec())),
                _ => {
                    for part in slice.chunks_exact(item.width) {
                        result.push(item.read(part)?);
                    }
                }
            }
        }
        Ok(V::tuple(result))
    }
    fn offset(&self, len: usize, offset: i64, writing: bool) -> Py<usize> {
        let size = self.size;
        if offset < 0 {
            let back = offset.unsigned_abs() as usize;
            if back > len {
                return Err(problem(&format!(
                    "offset {offset} out of range for {len}-byte buffer"
                )));
            }
            if back < size {
                let reason = if writing {
                    "no space to pack"
                } else {
                    "not enough data to unpack"
                };
                return Err(problem(&format!(
                    "{reason} {size} bytes at offset {offset}"
                )));
            }
            return Ok(len - back);
        }
        // Both summands fit ssize_t, but their sum need not fit a signed offset.
        let end = offset as usize + size;
        if end > len {
            let (name, verb) = if writing {
                ("pack_into", "packing")
            } else {
                ("unpack_from", "unpacking")
            };
            return Err(problem(&format!(
                "{name} requires a buffer of at least {end} bytes for {verb} {size} bytes at offset {offset} (actual buffer size is {len})"
            )));
        }
        Ok(offset as usize)
    }
}
impl Vm {
    pub fn struct_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        let (lo, hi) = match n {
            "calcsize" => (1, 1),
            "pack" => (1, usize::MAX),
            "pack_into" => (3, usize::MAX),
            "unpack_from" => (2, 3),
            _ => (2, 2),
        };
        arity(n, args, lo, hi)?;
        let layout = Layout::parse(&args[0])?;
        match n {
            "calcsize" => Ok(V::int(layout.size as i64)),
            "pack" => layout.pack(self, &args[1..]).map(V::bytes),
            "pack_into" => self.with_buffer(&args[1], true, |cx, m| {
                if layout.arguments != args.len() - 3 {
                    return Err(problem(&format!(
                        "pack_into expected {} items for packing (got {})",
                        layout.arguments,
                        args.len() - 3
                    )));
                }
                let offset = cx.index(&args[2])?;
                let start = layout.offset(m.writable()?, offset, true)?;
                let bytes = layout.pack(cx, &args[3..])?;
                m.write_contiguous(start, &bytes)?;
                ok()
            }),
            "unpack" | "unpack_from" => self.with_buffer(&args[1], false, |cx, m| {
                let offset = args.get(2).map(|v| cx.index(v)).transpose()?.unwrap_or(0);
                m.read_contiguous(|input| {
                    if n == "unpack" {
                        return layout.unpack(input);
                    }
                    let start = layout.offset(input.len(), offset, false)?;
                    layout.unpack(&input[start..start + layout.size])
                })
            }),
            _ => Err(unsupported(n)),
        }
    }
}
