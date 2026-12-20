//! printf-style interpolation uses a single argument cursor for values and
//! star widths. Byte formats use a lossless one-byte alphabet.
use super::*;
use crate::methods::binary::bytes_data;

fn latin(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}
fn raw(text: &str) -> Vec<u8> {
    text.chars().map(|c| c as u8).collect()
}
type Chars<'a> = std::iter::Peekable<std::iter::Enumerate<std::str::Chars<'a>>>;

struct Arguments<'a> {
    items: &'a [V],
    cursor: usize,
    tuple: bool,
    mapping: bool,
}
impl<'a> Arguments<'a> {
    fn missing(&self) -> V {
        ty(format!(
            "not enough arguments for format string (got {})",
            self.items.len()
        ))
    }
    fn take(&mut self) -> Py<&'a V> {
        let item = self.items.get(self.cursor).ok_or_else(|| self.missing())?;
        self.cursor += 1;
        Ok(item)
    }
    fn size(&mut self, it: &mut Chars<'_>, at: usize, role: &str) -> Py<i64> {
        if it.next_if(|(_, c)| *c == '*').is_some() {
            if self.mapping {
                return Err(value_error(format!(
                    "* cannot be used with a parenthesised mapping key at position {at}"
                )));
            }
            if self.cursor + 1 >= self.items.len() {
                return Err(self.missing());
            }
            let x = self.take()?;
            let index = self.cursor;
            if !x.storage().is_int() {
                return Err(ty(format!(
                    "format argument {index}: * requires int, not {}",
                    x.type_name()
                )));
            }
            let n = x
                .storage()
                .integer()
                .and_then(|v| v.to_i64())
                .filter(|v| v.unsigned_abs() <= 10_000_000)
                .ok_or_else(|| overflow(format!("format argument {index}: too big for {role}")))?;
            return Ok(n);
        }
        let mut n = 0;
        while let Some((_, c)) = it.next_if(|(_, c)| c.is_ascii_digit()) {
            n = n * 10 + i64::from(c as u8 - b'0');
            if n > 10_000_000 {
                return Err(value_error(format!("{role} too big at position {at}")));
            }
        }
        Ok(n)
    }
    fn label(&self, key: Option<&str>, binary: bool) -> String {
        if let Some(key) = key {
            format!("format argument {}", quote(key, binary, binary))
        } else if self.tuple {
            format!("format argument {}", self.cursor)
        } else {
            "format argument".into()
        }
    }
}
fn unknown(at: usize, index: usize, code: char, binary: bool) -> V {
    if code.is_ascii_alphabetic() {
        return value_error(format!("unsupported format %{code} at position {at}"));
    }
    let raw = code as u32;
    let description = if (' '..='~').contains(&code) {
        quote(&code.to_string(), false, false)
    } else if binary {
        format!("with code 0x{raw:02x}")
    } else if pyaot_unicode::printable(code) {
        format!("'{code}' (U+{raw:04X})")
    } else {
        format!("U+{raw:04X}")
    };
    value_error(format!(
        "stray % at position {at} or unexpected format character {description} at position {index}"
    ))
}
impl Vm {
    pub fn byte_percent(&mut self, fmt: &V, values: &V) -> Py {
        let template = latin(&bytes_data(fmt)?);
        let text = if matches!(fmt.obj(), Some(Obj::ByteArray(_))) {
            self.with_buffer(fmt, false, |vm, _| vm.printf(&template, values, true))?
        } else {
            self.printf(&template, values, true)?
        };
        let bytes = raw(&text);
        Ok(if matches!(fmt.obj(), Some(Obj::Bytes(_))) {
            V::bytes(bytes)
        } else {
            V::bytearray(bytes)
        })
    }
    pub fn percent(&mut self, fmt: &str, values: &V) -> Py<String> {
        self.printf(fmt, values, false)
    }
    fn printf(&mut self, fmt: &str, values: &V, binary: bool) -> Py<String> {
        let (items, tuple) = if let Some(Obj::Tuple(t)) = values.storage().obj() {
            (t.as_slice(), true)
        } else {
            (std::slice::from_ref(values), false)
        };
        let mut args = Arguments {
            items,
            tuple,
            cursor: 0,
            mapping: false,
        };
        let mut out = String::new();
        let mut it = fmt.chars().enumerate().peekable();
        while let Some((at, c)) = it.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            if it.next_if(|(_, c)| *c == '%').is_some() {
                out.push('%');
                continue;
            }
            let mut key_text = None;
            let mapped = if it.next_if(|(_, c)| *c == '(').is_some() {
                args.mapping = true;
                let mut key = String::new();
                let mut depth = 1u32;
                for (_, c) in it.by_ref() {
                    if c == '(' {
                        depth += 1
                    }
                    if c == ')' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    key.push(c);
                }
                if depth != 0 {
                    return Err(value_error(format!(
                        "stray % or incomplete format key at position {at}"
                    )));
                }
                if !values.storage().is_dict()
                    && !values.is_user()
                    && !matches!(values.obj(), Some(Obj::Proxy(_)))
                {
                    return Err(ty(format!(
                        "format requires a mapping, not {}",
                        values.type_name()
                    )));
                }
                let k = if binary {
                    V::bytes(raw(&key))
                } else {
                    V::str(&key)
                };
                key_text = Some(key);
                Some(self.get_item(values, &k)?)
            } else if args.mapping {
                return Err(value_error(format!(
                    "format requires a parenthesised mapping key at position {at}"
                )));
            } else {
                None
            };
            let flags =
                std::iter::from_fn(|| it.next_if(|(_, ch)| "#0- +".contains(*ch)).map(|(_, c)| c))
                    .collect::<String>();
            let width = args.size(&mut it, at, "width")?;
            let left = flags.contains('-') || width < 0;
            let width = width.unsigned_abs() as usize;
            let precision = if it.next_if(|(_, c)| *c == '.').is_some() {
                Some(args.size(&mut it, at, "precision")?.max(0) as usize)
            } else {
                None
            };
            it.next_if(|(_, c)| "hlL".contains(*c));
            let (index, code) = it
                .next()
                .ok_or_else(|| value_error(format!("stray % at position {at}")))?;
            if !"diuoxXeEfFgGcsra".contains(code) && !(binary && code == 'b') {
                return Err(unknown(at, index, code, binary));
            }
            let v = if let Some(v) = mapped.as_ref() {
                v
            } else {
                args.take()?
            };
            let kind = || {
                if let Some(Obj::Instance { class, .. }) = v.obj()
                    && let Some(Obj::Class(c)) = class.borrow().obj()
                {
                    c.qualname.borrow().text().unwrap_or(&c.name).to_owned()
                } else {
                    v.type_name().into_owned()
                }
            };
            let invalid = |what: &str, got: String| {
                let label = args.label(key_text.as_deref(), binary);
                let code = if binary && code == 's' { 'b' } else { code };
                ty(format!("{label}: %{code} requires {what}, not {got}"))
            };
            let numeric = "diuoxXeEfFgG".contains(code);
            let mut prefix = String::new();
            let sign = if flags.contains('+') {
                "+"
            } else if flags.contains(' ') {
                " "
            } else {
                ""
            };
            let body = match code {
                'd' | 'i' | 'u' | 'x' | 'X' | 'o' => {
                    let radix = if code == 'o' {
                        8
                    } else if matches!(code, 'x' | 'X') {
                        16
                    } else {
                        10
                    };
                    let has_index = v.storage().is_int()
                        || v.is_user()
                            && self.class_lookup(&self.type_of(v)?, "__index__").is_some();
                    let n = if radix != 10 {
                        if !has_index {
                            return Err(invalid("an integer", kind()));
                        }
                        self.index_integer(v)?
                    } else {
                        if !v.storage().is_num()
                            && !has_index
                            && !(v.is_user()
                                && self.class_lookup(&self.type_of(v)?, "__int__").is_some())
                        {
                            return Err(invalid("a real number", kind()));
                        }
                        self.construct("int", std::slice::from_ref(v), &Kw::new())?
                            .integer()
                            .unwrap()
                    };
                    prefix.push_str(if n.is_negative() { "-" } else { sign });
                    if flags.contains('#') && radix != 10 {
                        prefix.push('0');
                        prefix.push(code)
                    }
                    let mut digits = if radix == 10 {
                        self.integer_string(&n.abs())?
                    } else {
                        n.abs().to_str_radix(radix)
                    };
                    if code == 'X' {
                        digits.make_ascii_uppercase()
                    }
                    format!(
                        "{}{}",
                        "0".repeat(precision.unwrap_or(0).saturating_sub(digits.len())),
                        digits
                    )
                }
                'e' | 'E' | 'g' | 'G' | 'f' | 'F' => {
                    if !v.storage().is_num()
                        && !(v.is_user()
                            && ["__index__", "__float__"].iter().any(|name| {
                                self.type_of(v)
                                    .is_ok_and(|cls| self.class_lookup(&cls, name).is_some())
                            }))
                    {
                        return Err(invalid("a real number", kind()));
                    }
                    let x = self.real(v)?;
                    prefix.push_str(if x.is_sign_negative() && !x.is_nan() {
                        "-"
                    } else {
                        sign
                    });
                    let alt = if flags.contains('#') { "#" } else { "" };
                    self.format(
                        &V::float(x.abs()),
                        0,
                        &format!("{alt}.{}{code}", precision.unwrap_or(6)),
                    )?
                }
                'c' => {
                    let required = if binary {
                        "an integer in range(256) or a single byte"
                    } else {
                        "an integer or a unicode character"
                    };
                    if !binary && let Some(text) = v.text() {
                        if pytext::len(text) != 1 {
                            return Err(invalid(
                                required,
                                format!("a string of length {}", pytext::len(text)),
                            ));
                        }
                        text.to_owned()
                    } else if binary
                        && matches!(v.storage().obj(), Some(Obj::Bytes(_) | Obj::ByteArray(_)))
                    {
                        let bytes = bytes_data(v)?;
                        if bytes.len() != 1 {
                            return Err(invalid(
                                required,
                                format!(
                                    "a {} object of length {}",
                                    v.storage().type_name(),
                                    bytes.len()
                                ),
                            ));
                        }
                        latin(&bytes)
                    } else {
                        if !v.storage().is_int()
                            && !(v.is_user()
                                && self.class_lookup(&self.type_of(v)?, "__index__").is_some())
                        {
                            return Err(invalid(required, kind()));
                        }
                        let point = self
                            .index_integer(v)?
                            .to_u32()
                            .filter(|&n| n <= if binary { 255 } else { 0x10ffff })
                            .ok_or_else(|| {
                                let label = args.label(key_text.as_deref(), binary);
                                let limit = if binary { "256" } else { "0x110000" };
                                overflow(format!("{label}: %c argument not in range({limit})"))
                            })?;
                        pytext::one(point)
                    }
                }
                's' | 'r' | 'a' | 'b' => {
                    let s = match (binary, code) {
                        (true, 's' | 'b') => {
                            let b = if let Ok(bytes) = bytes_data(v) {
                                bytes
                            } else if let Some(f) = self.special(v, "__bytes__")? {
                                bytes_data(&self.call0(&f)?)?
                            } else {
                                return Err(invalid(
                                    "a bytes-like object, or an object that implements __bytes__",
                                    kind(),
                                ));
                            };
                            latin(&b)
                        }
                        (false, 's') => self.string(v)?,
                        (false, 'r') => self.repr(v)?,
                        (false, 'b') => unreachable!(),
                        _ => self.ascii(v)?,
                    };
                    pytext::units(&s)
                        .take(precision.unwrap_or(usize::MAX))
                        .collect()
                }
                _ => unreachable!(),
            };
            let pad = width.saturating_sub(prefix.len() + pytext::len(&body));
            let zero = numeric && flags.contains('0') && !left;
            if !left && !zero {
                out.extend(std::iter::repeat_n(' ', pad))
            }
            out.push_str(&prefix);
            if zero {
                out.extend(std::iter::repeat_n('0', pad))
            }
            out.push_str(&body);
            if left {
                out.extend(std::iter::repeat_n(' ', pad))
            }
        }
        if args.cursor < items.len() && !args.mapping && !values.storage().is_dict() {
            let kind = if binary { "bytes" } else { "string" };
            return Err(ty(format!(
                "not all arguments converted during {kind} formatting (required {}, got {})",
                args.cursor,
                items.len()
            )));
        }
        Ok(out)
    }
}
