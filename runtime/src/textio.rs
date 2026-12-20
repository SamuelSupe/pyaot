//! Text is decoded before applying read(size). File offsets stay byte based.
//! In-memory StringIO has a separate character-indexed seek namespace.
use super::*;
use pyaot_unicode::legacy;
use std::io::BufRead;

#[derive(Copy, Clone, Default, PartialEq)]
pub enum Newline {
    #[default]
    Universal,
    Keep,
    Lf,
    Cr,
    CrLf,
}
impl Newline {
    pub fn parse(arg: Option<&V>, memory: bool) -> Py<Self> {
        if memory && arg.is_none() {
            return Ok(Self::Lf);
        }
        let Some(v) = arg.filter(|v| !v.is_none()) else {
            return Ok(Self::Universal);
        };
        match v.as_str()? {
            "" => Ok(Self::Keep),
            "\n" => Ok(Self::Lf),
            "\r" => Ok(Self::Cr),
            "\r\n" => Ok(Self::CrLf),
            _ => Err(value_error("illegal newline value")),
        }
    }
    pub fn translate(self, s: &str, mem: bool) -> String {
        match self {
            Self::Cr => s.replace('\n', "\r"),
            Self::CrLf => s.replace('\n', "\r\n"),
            Self::Universal if mem => s.replace("\r\n", "\n").replace('\r', "\n"),
            _ => s.into(),
        }
    }
    pub fn note(self, flags: &Cell<u8>, text: &str) {
        if !matches!(self, Self::Universal | Self::Keep) {
            return;
        }
        let mut it = text.chars().peekable();
        while let Some(ch) = it.next() {
            match ch {
                '\r' if it.peek() == Some(&'\n') => {
                    it.next();
                    flags.set(flags.get() | 4);
                }
                '\r' => flags.set(flags.get() | 1),
                '\n' => flags.set(flags.get() | 2),
                _ => {}
            }
        }
    }
    pub fn stop(self, ch: char, prev: Option<char>) -> bool {
        match self {
            Self::Universal | Self::Keep => ch == '\n' || ch == '\r',
            Self::Lf => ch == '\n',
            Self::Cr => ch == '\r',
            Self::CrLf => ch == '\n' && prev == Some('\r'),
        }
    }
}
pub fn newline_value(bits: u8) -> V {
    let list = ["\r", "\n", "\r\n"]
        .into_iter()
        .enumerate()
        .filter(|(i, _)| bits & (1 << i) != 0)
        .map(|(_, v)| V::str(v))
        .collect::<Vec<_>>();
    match list.len() {
        0 => V::NONE,
        1 => list[0].clone(),
        _ => V::tuple(list),
    }
}

pub fn memory_read(
    data: &[u32],
    pos: &mut usize,
    count: Option<usize>,
    line: bool,
    nl: Newline,
) -> String {
    let start = (*pos).min(data.len());
    let end = start
        .saturating_add(count.unwrap_or(usize::MAX))
        .min(data.len());
    let mut next = start;
    while next < end {
        let ch = char::from_u32(data[next]).unwrap_or('\0');
        let prev = next.checked_sub(1).and_then(|i| char::from_u32(data[i]));
        next += 1;
        if line && nl.stop(ch, prev) {
            if nl == Newline::Keep && ch == '\r' && next < end && data[next] == 10 {
                next += 1;
            }
            break;
        }
    }
    if *pos <= data.len() {
        *pos = next;
    }
    pytext::from_points(data[start..next].iter().copied())
}

#[derive(Default)]
pub struct State {
    selected: Cell<Option<&'static str>>,
    encoder: Cell<Option<u64>>,
    decoder: Cell<Option<u64>>,
    unfinished: RefCell<String>,
    lookahead: RefCell<std::collections::VecDeque<u8>>,
    pending: RefCell<std::collections::VecDeque<u32>>,
}
fn body(codec: &'static str) -> &'static str {
    match codec {
        "utf-8-sig" => "utf-8",
        "utf-16" => "utf-16-le",
        "utf-32" => "utf-32-le",
        _ => codec,
    }
}
impl State {
    pub fn encode(&self, s: &str, f: &Stream) -> Py<Vec<u8>> {
        let codec = codec::canonical(&f.encoding)?;
        if codec::is_cjk(codec) {
            let mut input = std::mem::take(&mut *self.unfinished.borrow_mut());
            let old = input.len();
            input.push_str(s);
            let state = self
                .encoder
                .get()
                .unwrap_or_else(|| legacy::initial(codec, true));
            let (bytes, n, bits) = match codec::encode_chunk(codec, &input, &f.errors, false, state)
            {
                Ok(chunk) => chunk,
                Err(err) => {
                    input.truncate(old);
                    self.unfinished.replace(input);
                    return Err(err);
                }
            };
            self.encoder.set(Some(bits));
            let mut tail = self.unfinished.borrow_mut();
            for point in pytext::points(&input).skip(n) {
                pytext::push(&mut tail, point)
            }
            self.selected.set(Some(codec));
            return Ok(bytes);
        }
        let bytes = codec::encode(
            s,
            if self.selected.get().is_none() {
                codec
            } else {
                body(codec)
            },
            &f.errors,
        )?;
        self.selected.set(Some(body(codec)));
        Ok(bytes)
    }
    pub fn position(&self, encoding: &str, pos: u64) -> Py<()> {
        self.forget_buffer();
        self.decoder.set(None);
        self.encoder.set(None);
        self.unfinished.borrow_mut().clear();
        if pos == 0 {
            self.selected.set(None)
        } else if self.selected.get().is_none() {
            self.selected.set(Some(body(codec::canonical(encoding)?)))
        }
        Ok(())
    }
    pub fn unread(&self) -> i64 {
        self.lookahead.borrow().len() as i64
    }
    pub fn forget_buffer(&self) {
        self.pending.borrow_mut().clear();
        self.lookahead.borrow_mut().clear();
    }
    fn put_back(&self, bytes: &[u8]) {
        let mut ahead = self.lookahead.borrow_mut();
        for &b in bytes.iter().rev() {
            ahead.push_front(b);
        }
    }
    fn take(&self, reader: &mut impl BufRead) -> Py<Option<u8>> {
        if let Some(b) = self.lookahead.borrow_mut().pop_front() {
            return Ok(Some(b));
        }
        let byte = reader.fill_buf().map_err(os_error)?.first().copied();
        if byte.is_some() {
            reader.consume(1)
        }
        Ok(byte)
    }
    fn start(&self, reader: &mut impl BufRead, f: &Stream) -> Py<&'static str> {
        if let Some(name) = self.selected.get() {
            return Ok(name);
        }
        let name = codec::canonical(&f.encoding)?;
        let mut selected = body(name);
        let n = match name {
            "utf-16" => 2,
            "utf-32" => 4,
            "utf-8-sig" => 3,
            _ => 0,
        };
        if n > 0 {
            let mut head = vec![];
            for _ in 0..n {
                if let Some(b) = self.take(reader)? {
                    head.push(b)
                } else {
                    break;
                }
                if name == "utf-8-sig" && ![239, 187, 191].starts_with(&head) {
                    break;
                }
            }
            match (name, head.as_slice()) {
                ("utf-8-sig", [239, 187, 191])
                | ("utf-16", [255, 254])
                | ("utf-32", [255, 254, 0, 0]) => {}
                ("utf-16", [254, 255]) => selected = "utf-16-be",
                ("utf-32", [0, 0, 254, 255]) => selected = "utf-32-be",
                ("utf-8-sig", _) => self.put_back(&head),
                (_, _) if head.len() < n => self.put_back(&head),
                _ => {
                    return Err(err(
                        "UnicodeError",
                        format!("{} stream does not start with BOM", name.to_uppercase()),
                    ));
                }
            }
        }
        self.selected.set(Some(selected));
        Ok(selected)
    }
    // Escapes and UTF-7 shifts have no fixed maximum length. Complete a
    // logical unit before decoding, preserving additional decoded points.
    fn variable(
        &self,
        reader: &mut impl BufRead,
        first: u8,
        name: &str,
        policy: &str,
    ) -> Py<String> {
        let mut bytes = vec![first];
        if name == "punycode" {
            bytes.extend(self.lookahead.borrow_mut().drain(..));
            reader.read_to_end(&mut bytes).map_err(os_error)?;
        } else if name == "utf-7" {
            if first == b'+' {
                while let Some(byte) = self.take(reader)? {
                    bytes.push(byte);
                    if !byte.is_ascii_alphanumeric() && !matches!(byte, b'+' | b'/') {
                        break;
                    }
                }
            }
        } else if first == b'\\'
            && let Some(kind) = self.take(reader)?
        {
            bytes.push(kind);
            let raw = name == "raw-unicode-escape";
            let count = match kind {
                b'u' => 4,
                b'U' => 8,
                b'x' if !raw => 2,
                _ => 0,
            };
            for _ in 0..count {
                let Some(byte) = self.take(reader)? else {
                    break;
                };
                if !byte.is_ascii_hexdigit() {
                    self.put_back(&[byte]);
                    break;
                }
                bytes.push(byte);
            }
            if !raw && matches!(kind, b'0'..=b'7') {
                for _ in 0..2 {
                    let Some(byte) = self.take(reader)? else {
                        break;
                    };
                    if !matches!(byte, b'0'..=b'7') {
                        self.put_back(&[byte]);
                        break;
                    }
                    bytes.push(byte);
                }
            } else if !raw
                && kind == b'N'
                && let Some(byte) = self.take(reader)?
            {
                if byte == b'{' {
                    bytes.push(byte);
                    while let Some(byte) = self.take(reader)? {
                        bytes.push(byte);
                        if byte == b'}' {
                            break;
                        }
                    }
                } else {
                    self.put_back(&[byte])
                }
            }
        }
        codec::decode(&bytes, name, policy)
    }
    // Consume whole shift sequences, retaining incomplete bytes until EOF.
    // A designation may emit no text. An invalid lead may have required us
    // to look ahead into the following character.
    fn shifted(
        &self,
        reader: &mut impl BufRead,
        first: u8,
        name: &str,
        policy: &str,
    ) -> Py<String> {
        let mut raw = vec![first];
        let state = self
            .decoder
            .get()
            .unwrap_or_else(|| legacy::initial(name, false));
        let mut last = false;
        loop {
            let (value, used, next) = codec::decode_chunk(name, &raw, policy, last, state)?;
            if used > 0 || last {
                self.put_back(&raw[used..]);
                self.decoder.set(Some(next));
                return Ok(value);
            }
            if let Some(b) = self.take(reader)? {
                raw.push(b)
            } else {
                last = true;
            }
        }
    }
    fn next_char(&self, reader: &mut impl BufRead, f: &Stream, codec: &str) -> Py<Option<u32>> {
        if let Some(c) = self.pending.borrow_mut().pop_front() {
            return Ok(Some(c));
        }
        loop {
            let Some(b) = self.take(reader)? else {
                return Ok(None);
            };
            if (b < 128 && matches!(codec, "utf-8" | "ascii")) || codec == "latin-1" {
                return Ok(Some(b as u32));
            }
            if legacy::stateful(codec)
                || matches!(
                    codec,
                    "utf-7" | "unicode-escape" | "raw-unicode-escape" | "punycode"
                )
            {
                let decoded = if legacy::stateful(codec) {
                    self.shifted(reader, b, codec, &f.errors)?
                } else {
                    self.variable(reader, b, codec, &f.errors)?
                };
                let mut points = pytext::points(&decoded);
                if let Some(cp) = points.next() {
                    self.pending.borrow_mut().extend(points);
                    return Ok(Some(cp));
                }
                continue;
            }
            let mut bytes = [0u8; 8];
            bytes[0] = b;
            let mut n = 1;
            loop {
                let need = if f.errors == "surrogatepass"
                    && codec == "utf-8"
                    && bytes[0] == 0xed
                    && (n == 1
                        || (0xa0..=0xbf).contains(&bytes[1])
                            && (n == 2 || (0x80..=0xbf).contains(&bytes[2])))
                {
                    3
                } else {
                    codec::needed_unit(codec, &bytes[..n])
                };
                if need <= n {
                    self.put_back(&bytes[need..n]);
                    n = need;
                    break;
                }
                let Some(c) = self.take(reader)? else { break };
                bytes[n] = c;
                n += 1;
            }
            let decoded = codec::decode(&bytes[..n], codec, &f.errors)?;
            let mut it = pytext::points(&decoded);
            if let Some(first) = it.next() {
                self.pending.borrow_mut().extend(it);
                return Ok(Some(first));
            }
        }
    }
    fn at_lf(&self, reader: &mut impl BufRead, f: &Stream, codec: &str, consume: bool) -> Py<bool> {
        if legacy::stateful(codec)
            || matches!(
                codec,
                "unicode-escape" | "raw-unicode-escape" | "utf-7" | "punycode"
            )
        {
            let ch = self.next_char(reader, f, codec)?;
            if let Some(cp) = ch
                && (!consume || cp != 10)
            {
                self.pending.borrow_mut().push_front(cp);
            }
            return Ok(ch == Some(10));
        }
        let next = self.pending.borrow().front().copied();
        if let Some(ch) = next {
            if consume && ch == 10 {
                self.pending.borrow_mut().pop_front();
            }
            return Ok(ch == 10);
        }
        let bytes = if matches!(codec, "utf-8" | "ascii" | "latin-1") {
            vec![10]
        } else {
            codec::encode("\n", codec, "strict")?
        };
        let mut raw = vec![];
        for expected in &bytes {
            let Some(b) = self.take(reader)? else { break };
            raw.push(b);
            if b != *expected {
                break;
            }
        }
        let found = bytes == raw;
        if !consume || !found {
            self.put_back(&raw)
        }
        Ok(found)
    }
}
pub fn read(reader: &mut impl BufRead, f: &Stream, count: Option<usize>, line: bool) -> Py {
    if f.binary {
        let mut data = vec![];
        let mut input = std::io::Read::take(&mut *reader, count.unwrap_or(usize::MAX) as u64);
        if line {
            input.read_until(b'\n', &mut data).map_err(os_error)?;
        } else {
            std::io::Read::read_to_end(&mut input, &mut data).map_err(os_error)?;
        }
        return Ok(V::bytes(data));
    }
    if count == Some(0) {
        return Ok(V::str(""));
    }
    let state = &f.text;
    let codec = state.start(reader, f)?;
    if !line && count.is_none() {
        let mut raw = state.lookahead.borrow_mut().drain(..).collect::<Vec<_>>();
        reader.read_to_end(&mut raw).map_err(os_error)?;
        let mut decoded = pytext::from_points(state.pending.borrow_mut().drain(..));
        if legacy::stateful(codec) {
            let flags = state
                .decoder
                .get()
                .unwrap_or_else(|| legacy::initial(codec, false));
            let (tail, _, next) = codec::decode_chunk(codec, &raw, &f.errors, true, flags)?;
            state.decoder.set(Some(next));
            decoded.push_str(&tail);
        } else {
            decoded.push_str(&codec::decode(&raw, codec, &f.errors)?);
        }
        f.newline.get().note(&f.newlines, &decoded);
        return Ok(V::str(if f.newline.get() == Newline::Universal {
            f.newline.get().translate(&decoded, true)
        } else {
            decoded
        }));
    }
    let mut used = 0;
    let mut result = String::new();
    let mut previous = None;
    while count.is_none_or(|n| used < n) {
        let Some(cp) = state.next_char(reader, f, codec)? else {
            break;
        };
        let ch = char::from_u32(cp).unwrap_or('\0');
        used += 1;
        if matches!(f.newline.get(), Newline::Universal | Newline::Keep) {
            if ch == '\r' {
                let replace = f.newline.get() == Newline::Universal;
                let consume = replace || count.is_none_or(|n| used < n);
                let pair = state.at_lf(reader, f, codec, consume)?;
                f.newlines.set(f.newlines.get() | if pair { 4 } else { 1 });
                if replace {
                    result.push('\n')
                } else {
                    result.push('\r');
                    if pair && consume {
                        result.push('\n');
                        used += 1
                    }
                }
                if line {
                    break;
                }
                previous = Some('\r');
                continue;
            }
            if ch == '\n' {
                f.newlines.set(f.newlines.get() | 2);
            }
        }
        pytext::push(&mut result, cp);
        if line && f.newline.get().stop(ch, previous) {
            break;
        }
        previous = Some(ch);
    }
    Ok(V::str(result))
}
