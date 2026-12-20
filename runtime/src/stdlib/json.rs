//! The scanner carries byte offsets internally. JSONDecodeError positions are
//! Unicode code points, including when the failing input spans multiple lines.
use super::*;
use std::fmt::Write;

fn flag(cx: &mut Vm, kw: &Kw, key: &str, default: bool) -> Py<bool> {
    kw.get(key)
        .map(|v| cx.truth(v))
        .transpose()
        .map(|x| x.unwrap_or(default))
}
struct Decoder<'a> {
    data: &'a str,
    pos: usize,
    options: &'a Kw,
    strict: bool,
    exception: V,
    keys: std::collections::HashMap<String, V>,
}
impl Decoder<'_> {
    fn error(&self, message: &str, offset: usize) -> V {
        let before = &self.data[..offset];
        let at = before.chars().count();
        let line = before.bytes().filter(|&b| b == b'\n').count() + 1;
        let col = before.rsplit('\n').next().unwrap().chars().count() + 1;
        let msg = format!("{message}: line {line} column {col} (char {at})");
        let e = Fault::make("JSONDecodeError", self.exception.clone(), vec![V::str(msg)]);
        let attrs = e.attrs().unwrap();
        attrs.put("msg", V::str(message));
        attrs.put("doc", V::str(self.data));
        for (key, value) in [("pos", at), ("lineno", line), ("colno", col)] {
            attrs.put(key, V::int(value as i64));
        }
        e
    }
    fn peek(&self) -> Option<u8> {
        self.data.as_bytes().get(self.pos).copied()
    }
    fn accept(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\r' | b'\n' | b'\t')) {
            self.pos += 1;
        }
    }
    fn hook(&self, n: &str) -> Option<&V> {
        self.options.get(n).filter(|f| !f.is_none())
    }
    fn string(&mut self) -> Py {
        let start = self.pos;
        self.pos += 1;
        let mut piece = self.pos;
        let mut out = String::new();
        loop {
            match self.peek() {
                None => return Err(self.error("Unterminated string starting at", start)),
                Some(b'"') => {
                    let end = self.pos;
                    self.pos += 1;
                    if piece == start + 1 {
                        return Ok(V::str(&self.data[piece..end]));
                    }
                    out.push_str(&self.data[piece..end]);
                    return Ok(V::str(out));
                }
                Some(b'\\') => {
                    out.push_str(&self.data[piece..self.pos]);
                    self.pos += 1;
                    let Some(escaped) = self.peek() else {
                        return Err(self.error("Unterminated string starting at", start));
                    };
                    self.pos += 1;
                    out.push(match escaped {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\x08',
                        b'f' => '\x0c',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let first = self.hex_unit()?;
                            let mut scalar = first;
                            if (0xd800..=0xdbff).contains(&first)
                                && self.data[self.pos..].starts_with("\\u")
                            {
                                self.pos += 2;
                                let low = self.hex_unit()?;
                                if (0xdc00..=0xdfff).contains(&low) {
                                    scalar = 0x10000 + ((first - 0xd800) << 10) + low - 0xdc00;
                                } else {
                                    self.pos -= 6;
                                }
                            }
                            pytext::push(&mut out, scalar);
                            piece = self.pos;
                            continue;
                        }
                        _ => return Err(self.error("Invalid \\escape", self.pos - 2)),
                    });
                    piece = self.pos;
                }
                Some(c) if c < 32 && self.strict => {
                    return Err(self.error("Invalid control character at", self.pos));
                }
                _ => self.pos += 1,
            }
        }
    }
    fn hex_unit(&mut self) -> Py<u32> {
        let start = self.pos;
        let Some(s) = self.data.get(start..start + 4) else {
            return Err(self.error("Invalid \\uXXXX escape", start - 1));
        };
        if !s.as_bytes().iter().all(u8::is_ascii_hexdigit) {
            return Err(self.error("Invalid \\uXXXX escape", start - 1));
        }
        let v = u16::from_str_radix(s, 16)
            .map_err(|_| self.error("Invalid \\uXXXX escape", start - 1))?;
        self.pos += 4;
        Ok(v as u32)
    }
    fn digits(&mut self) -> bool {
        let start = self.pos;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
        }
        self.pos > start
    }
    fn number(&mut self, cx: &mut Vm) -> Py {
        let start = self.pos;
        self.accept(b'-');
        if !self.accept(b'0') && !self.digits() {
            return Err(self.error("Expecting value", start));
        }
        let mut fractional = false;
        if self.accept(b'.') {
            if self.digits() {
                fractional = true
            } else {
                self.pos -= 1
            }
        }
        let exp = self.pos;
        if self.accept(b'e') || self.accept(b'E') {
            if !self.accept(b'+') {
                self.accept(b'-');
            }
            if self.digits() {
                fractional = true
            } else {
                self.pos = exp
            }
        }
        let token = &self.data[start..self.pos];
        if let Some(f) = self.hook(if fractional {
            "parse_float"
        } else {
            "parse_int"
        }) {
            return cx.call1(f, &V::str(token));
        }
        if fractional {
            return token
                .parse::<f64>()
                .map(V::float)
                .map_err(|_| self.error("Expecting value", start));
        }
        cx.check_digits(token.trim_start_matches('-').len())?;
        token
            .parse::<BigInt>()
            .map(V::big)
            .map_err(|_| self.error("Expecting value", start))
    }
    fn value(&mut self, cx: &mut Vm, depth: usize) -> Py {
        if depth >= 512 {
            return Err(err(
                "RecursionError",
                "maximum recursion depth exceeded while decoding JSON",
            ));
        }
        if depth > 0 {
            self.ws()
        }
        match self.peek() {
            Some(b'"') => return self.string(),
            Some(b'[') => {
                self.pos += 1;
                self.ws();
                let mut items = vec![];
                if !self.accept(b']') {
                    loop {
                        items.push(self.value(cx, depth + 1)?);
                        self.ws();
                        if self.accept(b']') {
                            break;
                        }
                        if !self.accept(b',') {
                            return Err(self.error("Expecting ',' delimiter", self.pos));
                        }
                        let comma = self.pos - 1;
                        self.ws();
                        if self.peek() == Some(b']') {
                            return Err(
                                self.error("Illegal trailing comma before end of array", comma)
                            );
                        }
                    }
                }
                let items = V::list(items);
                if let Some(f) = self.hook("array_hook") {
                    return cx.call1(f, &items);
                }
                return Ok(items);
            }
            Some(b'{') => {
                self.pos += 1;
                self.ws();
                let m = V::dict();
                let mut pairs = vec![];
                if !self.accept(b'}') {
                    loop {
                        if self.peek() != Some(b'"') {
                            return Err(self.error(
                                "Expecting property name enclosed in double quotes",
                                self.pos,
                            ));
                        }
                        let key = self.string()?;
                        let key = self
                            .keys
                            .entry(key.as_str()?.to_owned())
                            .or_insert(key)
                            .clone();
                        self.ws();
                        if !self.accept(b':') {
                            return Err(self.error("Expecting ':' delimiter", self.pos));
                        }
                        let value = self.value(cx, depth + 1)?;
                        if self.hook("object_pairs_hook").is_some() {
                            pairs.push(V::tuple(vec![key, value]));
                        } else {
                            cx.put_item(&m, &key, &value)?;
                        }
                        self.ws();
                        if self.accept(b'}') {
                            break;
                        }
                        if !self.accept(b',') {
                            return Err(self.error("Expecting ',' delimiter", self.pos));
                        }
                        let comma = self.pos - 1;
                        self.ws();
                        if self.peek() == Some(b'}') {
                            return Err(
                                self.error("Illegal trailing comma before end of object", comma)
                            );
                        }
                    }
                }
                if let Some(f) = self.hook("object_pairs_hook") {
                    return cx.call1(f, &V::list(pairs));
                }
                if let Some(f) = self.hook("object_hook") {
                    return cx.call1(f, &m);
                }
                return Ok(m);
            }
            _ => {}
        }
        for (token, value) in [("null", V::NONE), ("true", V::TRUE), ("false", V::FALSE)] {
            if self.data[self.pos..].starts_with(token) {
                self.pos += token.len();
                return Ok(value);
            }
        }
        for (token, value) in [
            ("NaN", f64::NAN),
            ("Infinity", f64::INFINITY),
            ("-Infinity", f64::NEG_INFINITY),
        ] {
            if self.data[self.pos..].starts_with(token) {
                self.pos += token.len();
                if let Some(f) = self.hook("parse_constant") {
                    return cx.call1(f, &V::str(token));
                }
                return Ok(V::float(value));
            }
        }
        if matches!(self.peek(), Some(b'-' | b'0'..=b'9')) {
            return self.number(cx);
        }
        Err(self.error("Expecting value", self.pos))
    }
}

fn note(error: V, message: String) -> V {
    if let Some(f) = error.fault() {
        let _ = f.add_note(V::str(message));
    }
    error
}
struct Encoder {
    ascii: bool,
    sort: bool,
    skip: bool,
    allow_nan: bool,
    check_circular: bool,
    indent: Option<String>,
    item: String,
    key: String,
    default: Option<V>,
    active: HashSet<u64>,
    output: String,
    level: usize,
    encoder: Option<V>,
}
impl Encoder {
    fn new(cx: &mut Vm, kw: &Kw) -> Py<Self> {
        let indent = match kw.get("indent").filter(|x| !x.is_none()) {
            Some(v) if v.text().is_some() => Some(v.as_str()?.into()),
            Some(v) => {
                let w = v.as_i64()?.max(0) as usize;
                if w > 1_000_000 {
                    return Err(err("MemoryError", "indent too large"));
                }
                Some(" ".repeat(w))
            }
            _ => None,
        };
        let (item, key) = if let Some(s) = kw.get("separators").filter(|x| !x.is_none()) {
            let parts = cx.collect_iter(s)?;
            if parts.len() != 2 {
                return Err(value_error("separators must contain exactly two values"));
            }
            (parts[0].as_str()?.into(), parts[1].as_str()?.into())
        } else {
            (
                (if indent.is_some() { "," } else { ", " }).into(),
                ": ".into(),
            )
        };
        let level = kw
            .get("level")
            .map(|v| cx.index(v))
            .transpose()?
            .unwrap_or(0)
            .max(0) as usize;
        if let Some(s) = &indent
            && level.saturating_mul(s.len()) > isize::MAX as usize
        {
            return Err(err("MemoryError", "indentation is too large"));
        }
        let encoder = if flag(cx, kw, "native_quote", false)? {
            None
        } else {
            kw.get("encoder").cloned()
        };
        Ok(Self {
            level,
            encoder,
            check_circular: flag(cx, kw, "check_circular", true)?,
            ascii: flag(cx, kw, "ensure_ascii", true)?,
            sort: flag(cx, kw, "sort_keys", false)?,
            skip: flag(cx, kw, "skipkeys", false)?,
            allow_nan: flag(cx, kw, "allow_nan", true)?,
            indent,
            item,
            key,
            default: kw.get("default").filter(|x| !x.is_none()).cloned(),
            active: HashSet::new(),
            output: String::new(),
        })
    }
    fn newline(&mut self, depth: usize) -> Py<()> {
        if let Some(s) = &self.indent {
            self.output.push('\n');
            if !s.is_empty() {
                let count = depth.saturating_add(self.level);
                self.output
                    .py_reserve(s.len().saturating_mul(count))
                    .map_err(|_| err("MemoryError", "indentation is too large"))?;
                for _ in 0..count {
                    self.output.push_str(s)
                }
            }
        }
        Ok(())
    }
    fn quoted(&mut self, cx: &mut Vm, obj: &V) -> Py<()> {
        if let Some(encoder) = &self.encoder {
            let value = cx.call1(encoder, obj)?;
            self.output.push_str(value.as_str()?);
        } else {
            self.string(obj.as_str()?)
        }
        Ok(())
    }
    fn string(&mut self, s: &str) {
        self.output.push('"');
        for unit in pytext::units(s) {
            let cp = pytext::point(unit);
            let Some(c) = char::from_u32(cp) else {
                if self.ascii {
                    write!(&mut self.output, "\\u{cp:04x}").unwrap();
                } else {
                    self.output.push_str(unit)
                }
                continue;
            };
            match c {
                '"' => self.output.push_str("\\\""),
                '\\' => self.output.push_str("\\\\"),
                '\n' => self.output.push_str("\\n"),
                '\r' => self.output.push_str("\\r"),
                '\t' => self.output.push_str("\\t"),
                '\x08' => self.output.push_str("\\b"),
                '\x0c' => self.output.push_str("\\f"),
                _ if c < ' ' || self.ascii && c >= '\x7f' => {
                    for unit in c.encode_utf16(&mut [0; 2]) {
                        write!(&mut self.output, "\\u{unit:04x}").unwrap();
                    }
                }
                _ => self.output.push_str(unit),
            }
        }
        self.output.push('"');
    }
    fn primitive(&self, cx: &Vm, v: &V) -> Py<Option<String>> {
        Ok(Some(match v.id() {
            abi::TRUE => "true".into(),
            abi::FALSE => "false".into(),
            abi::NONE => "null".into(),
            _ if let Some(n) = v.integer() => cx.integer_string(&n)?,
            _ if let Some(Obj::Float(n)) = v.obj() => {
                if !self.allow_nan && !n.is_finite() {
                    return Err(value_error(format!(
                        "Out of range float values are not JSON compliant: {}",
                        convert::float_text(*n)
                    )));
                }
                if n.is_nan() {
                    "NaN".into()
                } else if *n == f64::INFINITY {
                    "Infinity".into()
                } else if *n == f64::NEG_INFINITY {
                    "-Infinity".into()
                } else {
                    convert::float_text(*n)
                }
            }
            _ => return Ok(None),
        }))
    }
    fn encode(&mut self, cx: &mut Vm, v: &V, depth: usize, level: usize) -> Py<()> {
        let original = v;
        let v = v.storage();
        if depth >= 512 {
            return Err(err(
                "RecursionError",
                "maximum recursion depth exceeded while encoding JSON",
            ));
        }
        if v.text().is_some() {
            return self.quoted(cx, original);
        }
        if let Some(s) = self.primitive(cx, v)? {
            self.output.push_str(&s);
            return Ok(());
        }
        if self.check_circular && !self.active.insert(v.id()) {
            return Err(value_error("Circular reference detected"));
        }
        match v.obj() {
            Some(Obj::List(_) | Obj::Tuple(_)) => {
                let xs = cx.iter(original)?;
                self.output.push('[');
                let mut i = 0;
                while let Some(x) = cx.next(&xs)? {
                    if i != 0 {
                        self.output.push_str(&self.item);
                    }
                    self.newline(level + 1)?;
                    self.encode(cx, &x, depth + 1, level + 1).map_err(|e| {
                        note(
                            e,
                            format!("when serializing {} item {i}", original.type_name()),
                        )
                    })?;
                    i += 1;
                }
                if i > 0 {
                    self.newline(level)?;
                }
                self.output.push(']');
            }
            Some(Obj::Dict(m, _)) => {
                self.output.push('{');
                let pairs = if original.identical(v) && !self.sort {
                    m.snapshot()
                } else {
                    let getter = cx.get_attr(original, "items")?;
                    let items = cx.call0(&getter)?;
                    let mut entries = cx.collect_iter(&items)?;
                    if self.sort {
                        cx.sort(&mut entries, &Kw::new())?
                    }
                    let mut pairs = Vec::with_capacity(entries.len());
                    for pair in entries {
                        let [key, value]: [V; 2] = cx
                            .collect_iter(&pair)?
                            .try_into()
                            .map_err(|_| value_error("items must contain pairs"))?;
                        pairs.push((key, value));
                    }
                    pairs
                };
                let mut first = true;
                for (k, value) in pairs {
                    let key = if k.text().is_some() {
                        k.clone()
                    } else if let Some(s) = self.primitive(cx, k.storage())? {
                        V::str(s)
                    } else if self.skip {
                        continue;
                    } else {
                        return Err(ty(format!(
                            "keys must be str, int, float, bool or None, not {}",
                            k.type_name()
                        )));
                    };
                    if !first {
                        self.output.push_str(&self.item);
                    }
                    first = false;
                    self.newline(level + 1)?;
                    self.quoted(cx, &key)?;
                    self.output.push_str(&self.key);
                    if let Err(e) = self.encode(cx, &value, depth + 1, level + 1) {
                        let label = cx.repr(&k).unwrap_or_else(|_| "<key>".into());
                        return Err(note(
                            e,
                            format!("when serializing {} item {label}", original.type_name()),
                        ));
                    }
                }
                if !first {
                    self.newline(level)?;
                }
                self.output.push('}');
            }
            _ if let Some(f) = &self.default => {
                let next = cx.call1(f, original)?;
                self.encode(cx, &next, depth + 1, level).map_err(|e| {
                    note(
                        e,
                        format!("when serializing {} object", original.type_name()),
                    )
                })?;
            }
            _ => {
                return Err(ty(format!(
                    "Object of type {} is not JSON serializable",
                    v.type_name()
                )));
            }
        }
        self.active.remove(&v.id());
        Ok(())
    }
}
impl Vm {
    pub fn json_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        match n {
            "scan" | "scanstring" => {
                arity(n, args, 2, 2)?;
                let raw = args[0].storage().as_str()?;
                let idx = self.index(&args[1])?;
                let string = n == "scanstring";
                let start = if string {
                    idx.checked_sub(1).unwrap_or(-1)
                } else {
                    idx
                };
                if start < 0 {
                    return Err(value_error("idx cannot be negative"));
                }
                let Some(pos) = raw.char_indices().nth(start as usize).map(|(i, _)| i) else {
                    if !string {
                        return Err(Fault::make("StopIteration", V::NONE, vec![V::int(idx)]));
                    }
                    return Err(value_error("end is out of bounds"));
                };
                let exception = self
                    .modules
                    .attr("json.decoder")
                    .and_then(|m| m.attrs()?.attr("JSONDecodeError"))
                    .unwrap_or_default();
                let mut dec = Decoder {
                    data: raw,
                    pos,
                    options: kw,
                    strict: flag(self, kw, "strict", true)?,
                    exception,
                    keys: Default::default(),
                };
                let value = if string {
                    // scanstring starts immediately after the opening quote.
                    if !raw.is_char_boundary(pos + 1) {
                        return Err(value_error("invalid string start"));
                    }
                    dec.string()?
                } else {
                    match dec.value(self, 0) {
                        Err(e)
                            if e.is_err("JSONDecodeError")
                                && e.attrs()
                                    .and_then(|a| a.attr("msg"))
                                    .is_some_and(|s| s.text() == Some("Expecting value"))
                                && e.attrs()
                                    .and_then(|a| a.attr("pos"))
                                    .is_some_and(|v| v.small() == Some(idx)) =>
                        {
                            return Err(Fault::make("StopIteration", V::NONE, vec![V::int(idx)]));
                        }
                        value => value?,
                    }
                };
                let end = start + raw[pos..dec.pos].chars().count() as i64;
                Ok(V::tuple(vec![value, V::int(end)]))
            }
            "quote" | "encode" => {
                arity(n, args, 1, 1)?;
                let mut enc = Encoder::new(self, kw)?;
                if n == "quote" {
                    enc.string(args[0].storage().as_str()?)
                } else {
                    enc.encode(self, &args[0], 0, 0)?
                }
                Ok(V::str(enc.output))
            }
            _ => Err(unsupported(format!("unknown JSON operation {n}"))),
        }
    }
}
