//! Shared parser for str.format and string.Formatter. Iterating on demand
//! preserves effects and exceptions in fields preceding a syntax error.
use super::*;

struct Part<'a> {
    literal: &'a str,
    name: Option<&'a str>,
    spec: &'a str,
    conversion: Option<char>,
}
fn part<'a>(s: &'a str, pos: &mut usize) -> Py<Option<Part<'a>>> {
    if *pos >= s.len() {
        return Ok(None);
    }
    let rest = &s[*pos..];
    let bare = |literal| {
        Some(Part {
            literal,
            name: None,
            spec: "",
            conversion: None,
        })
    };
    let Some(brace) = rest.find(['{', '}']) else {
        *pos = s.len();
        return Ok(bare(rest));
    };
    let open = rest.as_bytes()[brace];
    *pos += brace + 1;
    if s.as_bytes().get(*pos) == Some(&open) {
        *pos += 1;
        return Ok(bare(&rest[..=brace]));
    }
    if open == b'}' {
        return Err(value_error("Single '}' encountered in format string"));
    }
    if *pos == s.len() {
        return Err(value_error("Single '{' encountered in format string"));
    }
    let first = *pos;
    while let Some(byte) = s.as_bytes().get(*pos) {
        match byte {
            b'}' | b'!' | b':' => break,
            b'{' => return Err(value_error("unexpected '{' in field name")),
            b'[' => {
                *pos += 1;
                *pos += s[*pos..]
                    .find(']')
                    .ok_or_else(|| value_error("expected '}' before end of string"))?
                    + 1;
            }
            _ => *pos += 1,
        }
    }
    let field = &s[first..*pos];
    let conversion = if s.as_bytes().get(*pos) == Some(&b'!') {
        *pos += 1;
        let c = s[*pos..]
            .chars()
            .next()
            .ok_or_else(|| value_error("end of string while looking for conversion specifier"))?;
        *pos += c.len_utf8();
        if !matches!(s.as_bytes().get(*pos), Some(b':' | b'}')) {
            return Err(value_error("expected ':' after conversion specifier"));
        }
        Some(c)
    } else {
        None
    };
    let mut spec = "";
    if s.as_bytes().get(*pos) == Some(&b':') {
        *pos += 1;
        let first = *pos;
        let mut depth = 0;
        while let Some(byte) = s.as_bytes().get(*pos) {
            match byte {
                b'{' => depth += 1,
                b'}' if depth == 0 => break,
                b'}' => depth -= 1,
                _ => {}
            }
            *pos += 1;
        }
        spec = &s[first..*pos];
    }
    if s.as_bytes().get(*pos) != Some(&b'}') {
        return Err(value_error("expected '}' before end of string"));
    }
    *pos += 1;
    Ok(Some(Part {
        literal: &rest[..brace],
        name: Some(field),
        spec,
        conversion,
    }))
}
fn key(value: &str) -> Py<V> {
    if value.is_empty() {
        return Ok(V::str(value));
    }
    let mut index = 0i64;
    for c in value.chars() {
        let Some(n) = pyaot_unicode::properties(c).decimal() else {
            return Ok(V::str(value));
        };
        index = index
            .checked_mul(10)
            .and_then(|x| x.checked_add(n.into()))
            .ok_or_else(|| value_error("Too many decimal digits in format string"))?;
    }
    Ok(V::int(index))
}
fn first(path: &str) -> Py<(V, usize)> {
    let end = path.find(['.', '[']).unwrap_or(path.len());
    Ok((key(&path[..end])?, end))
}
fn component(s: &str, pos: &mut usize) -> Py<Option<(bool, V)>> {
    let rest = &s[*pos..];
    if rest.is_empty() {
        return Ok(None);
    }
    let attr = rest.starts_with('.');
    if !attr && !rest.starts_with('[') {
        return Err(value_error(
            "Only '.' or '[' may follow ']' in format field specifier",
        ));
    }
    let rest = &rest[1..];
    let end = if attr {
        rest.find(['.', '[']).unwrap_or(rest.len())
    } else {
        rest.find(']')
            .ok_or_else(|| value_error("Missing ']' in format string"))?
    };
    if end == 0 {
        return Err(value_error("Empty attribute in format string"));
    }
    *pos += 1 + end + usize::from(!attr);
    let name = &rest[..end];
    Ok(Some((attr, if attr { V::str(name) } else { key(name)? })))
}
pub fn module_call(op: &str, args: &[V], kw: &Kw) -> Py {
    arity(op, args, 1, 1)?;
    no_kw(op, kw)?;
    let s = args[0].as_str()?;
    if op == "_string.formatter_parser" {
        return Ok(V::iterator(IteratorState::Format(Rc::from(s), 0, false)));
    }
    let (head, pos) = first(s)?;
    Ok(V::tuple(vec![
        head,
        V::iterator(IteratorState::Format(Rc::from(s), pos, true)),
    ]))
}
pub fn step(s: &str, pos: &mut usize, field: bool) -> Py<Option<V>> {
    if field {
        return Ok(component(s, pos)?.map(|(attr, value)| V::tuple(vec![V::bool(attr), value])));
    }
    Ok(part(s, pos)?.map(|part| {
        V::tuple(vec![
            V::str(part.literal),
            part.name.map(V::str).unwrap_or_default(),
            if part.name.is_some() {
                V::str(part.spec)
            } else {
                V::NONE
            },
            part.conversion
                .map(|c| V::str(c.to_string()))
                .unwrap_or_default(),
        ])
    }))
}
#[derive(Default)]
enum Numbering {
    #[default]
    Start,
    Automatic(usize),
    Manual,
}
impl Vm {
    pub fn braces(&mut self, s: &str, args: &[V], kw: &Kw, mapping: Option<&V>) -> Py<String> {
        self.render_parts(s, args, kw, mapping, &mut Numbering::default(), 0)
    }
    fn render_parts(
        &mut self,
        s: &str,
        args: &[V],
        kw: &Kw,
        mapping: Option<&V>,
        numbering: &mut Numbering,
        depth: u8,
    ) -> Py<String> {
        if depth >= 2 {
            return Err(value_error("Max string recursion exceeded"));
        }
        let mut out = String::new();
        let mut pos = 0;
        while let Some(part) = part(s, &mut pos)? {
            out.push_str(part.literal);
            let Some(path) = part.name else { continue };
            let (key, mut at) = first(path)?;
            let mut value = if key.is_int() || key.text() == Some("") {
                if mapping.is_some() {
                    return Err(value_error("Format string contains positional fields"));
                }
                let i = if key.is_int() {
                    if matches!(numbering, Numbering::Automatic(_)) {
                        return Err(value_error(
                            "cannot switch from automatic field numbering to manual field specification",
                        ));
                    }
                    *numbering = Numbering::Manual;
                    key.as_i64()? as usize
                } else {
                    let next = match numbering {
                        Numbering::Start => 0,
                        Numbering::Automatic(n) => *n,
                        Numbering::Manual => {
                            return Err(value_error(
                                "cannot switch from manual field specification to automatic field numbering",
                            ));
                        }
                    };
                    *numbering = Numbering::Automatic(next + 1);
                    next
                };
                args.get(i).cloned().ok_or_else(|| {
                    index_error(format!(
                        "Replacement index {i} out of range for positional args tuple"
                    ))
                })?
            } else if let Some(m) = mapping {
                self.get_item(m, &key)?
            } else {
                kw.get(key.as_str()?)
                    .cloned()
                    .ok_or_else(|| self.key_error(&key))?
            };
            while let Some((attr, k)) = component(path, &mut at)? {
                value = if attr {
                    self.get_attr(&value, k.as_str()?)?
                } else {
                    self.get_item(&value, &k)?
                };
            }
            if let Some(conv) = part.conversion {
                value = V::str(match conv {
                    'a' => self.ascii(&value)?,
                    's' => self.string(&value)?,
                    'r' => self.repr(&value)?,
                    _ => return Err(value_error(format!("Unknown conversion specifier {conv}"))),
                });
            }
            let spec = if part.spec.contains(['{', '}']) {
                self.render_parts(part.spec, args, kw, mapping, numbering, depth + 1)?
            } else {
                part.spec.to_string()
            };
            out.push_str(&self.format(&value, 0, &spec)?);
        }
        Ok(out)
    }
}
