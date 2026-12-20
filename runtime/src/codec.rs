//! Shared conversions for bytes, str and file objects.
use super::*;
mod punycode;
mod registry;
mod utf;
mod utf7;
pub use utf7::decode_utf7;

pub fn os_decode(bytes: &[u8]) -> String {
    decode(bytes, "utf-8", "surrogateescape").expect("every OS byte string has a lossless decoding")
}
mod escape;
pub use escape::decode_escape;
mod errors;
pub use cjk::is_cjk;
use pyaot_unicode::legacy::{self as cjk, single};

// Python codec names cross a strict UTF-8 interface before alias lookup.
// Do not normalize away lone surrogates, even when the prefix is a valid codec.
fn validate_name(name: &str) -> Py<()> {
    if name.contains('\0') {
        return Err(value_error("embedded null character"));
    }
    if pytext::special(name) {
        encode(name, "utf-8", "strict")?;
    }
    Ok(())
}
pub fn canonical(name: &str) -> Py<&'static str> {
    validate_name(name)?;
    match name
        .to_ascii_lowercase()
        .replace(['-', '_', ' '], "")
        .as_str()
    {
        "utf7" | "u7" | "unicode11utf7" => Ok("utf-7"),
        "utf8" | "u8" | "utf" | "cp65001" => Ok("utf-8"),
        "utf8sig" => Ok("utf-8-sig"),
        "punycode" => Ok("punycode"),
        "rawunicodeescape" => Ok("raw-unicode-escape"),
        "unicodeescape" => Ok("unicode-escape"),
        "ascii" | "usascii" | "646" => Ok("ascii"),
        "latin1" | "iso88591" | "iso8859" | "latin" | "l1" => Ok("latin-1"),
        "utf16" => Ok("utf-16"),
        "utf16le" => Ok("utf-16-le"),
        "utf16be" => Ok("utf-16-be"),
        "utf32" => Ok("utf-32"),
        "utf32le" => Ok("utf-32-le"),
        "utf32be" => Ok("utf-32-be"),
        alias => cjk::lookup(alias)
            .ok_or_else(|| err("LookupError", format!("unknown encoding: {name}"))),
    }
}
fn failure(decode: bool, codec: &str, data: V, start: usize, end: usize, reason: &str) -> V {
    let class = if decode {
        "UnicodeDecodeError"
    } else {
        "UnicodeEncodeError"
    };
    let fields = [
        V::str(codec),
        data,
        V::int(start as i64),
        V::int(end as i64),
        V::str(reason),
    ];
    let error = Fault::make(class, V::NONE, fields.to_vec());
    for (key, value) in ["encoding", "object", "start", "end", "reason"]
        .into_iter()
        .zip(fields)
    {
        error.fault().unwrap().members().put(key, value);
    }
    error
}
fn handler(name: &str) -> V {
    err(
        "LookupError",
        format!("unknown error handler name '{name}'"),
    )
}
pub fn encode(text: &str, name: &str, policy: &str) -> Py<Vec<u8>> {
    let codec = canonical(name)?;
    if codec == "utf-7" {
        return Ok(utf7::encode(text));
    }
    if codec.starts_with("utf-") && pytext::special(text) {
        return utf::encode(text, codec, policy);
    }
    let mut out = Vec::new();
    match codec {
        "punycode" => return punycode::encode(text),
        "raw-unicode-escape" | "unicode-escape" => return Ok(escape::encode(text, codec)),
        "utf-8" => return Ok(text.as_bytes().to_vec()),
        "utf-8-sig" => {
            out.extend([239, 187, 191]);
            out.extend(text.as_bytes());
        }
        "utf-16" | "utf-16-le" | "utf-16-be" => {
            let be = codec.ends_with("be");
            if codec == "utf-16" {
                out.extend([255, 254]);
            }
            for c in text.encode_utf16() {
                out.extend(if be { c.to_be_bytes() } else { c.to_le_bytes() });
            }
        }
        "utf-32" | "utf-32-be" | "utf-32-le" => {
            let be = codec.ends_with("be");
            if codec == "utf-32" {
                out.extend([255, 254, 0, 0]);
            }
            for c in text.chars() {
                out.extend(if be {
                    (c as u32).to_be_bytes()
                } else {
                    (c as u32).to_le_bytes()
                });
            }
        }
        _ => return legacy_encode(codec, text, policy),
    }
    Ok(out)
}
fn invalid(
    out: &mut String,
    policy: &str,
    codec: &str,
    bytes: &[u8],
    from: usize,
    to: usize,
    reason: &str,
) -> Py<()> {
    match policy {
        "ignore" => {}
        "replace" => out.push('\u{fffd}'),
        "backslashreplace" => {
            for byte in &bytes[from..to] {
                out.push_str(&format!("\\x{byte:02x}"));
            }
        }
        "surrogateescape" if bytes[from..to].iter().all(|&v| v >= 128) => {
            for &b in &bytes[from..to] {
                pytext::push(out, 0xdc00 + b as u32)
            }
        }
        "strict" | "surrogatepass" | "surrogateescape" => {
            return Err(failure(
                true,
                codec,
                V::bytes(bytes.to_vec()),
                from,
                to,
                reason,
            ));
        }
        _ => return Err(handler(policy)),
    }
    Ok(())
}
pub fn decode(bytes: &[u8], name: &str, policy: &str) -> Py<String> {
    let codec = canonical(name)?;
    let mut out = String::new();
    match codec {
        "punycode" => return punycode::decode(bytes, policy),
        "utf-7" => return Ok(decode_utf7(bytes, policy, true)?.0),
        "raw-unicode-escape" | "unicode-escape" => {
            return Ok(decode_escape(codec, bytes, policy, true)?.0);
        }
        "utf-8" | "utf-8-sig" => {
            let data = if codec == "utf-8-sig" {
                bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes)
            } else {
                bytes
            };
            let mut offset = 0;
            while offset < data.len() {
                match std::str::from_utf8(&data[offset..]) {
                    Ok(rest) => {
                        pytext::append_str(&mut out, rest);
                        break;
                    }
                    Err(e) => {
                        let end = offset + e.valid_up_to();
                        pytext::append_str(
                            &mut out,
                            std::str::from_utf8(&data[offset..end]).expect("valid prefix"),
                        );
                        if policy == "surrogatepass"
                            && matches!(
                                data.get(end..end + 3),
                                Some([0xed, 0xa0..=0xbf, 0x80..=0xbf])
                            )
                        {
                            let cp = 0xd000
                                + ((data[end + 1] as u32 & 63) << 6)
                                + (data[end + 2] as u32 & 63);
                            pytext::push(&mut out, cp);
                            offset = end + 3;
                            continue;
                        }
                        offset = end + e.error_len().unwrap_or(data.len() - end);
                        let why = if e.error_len().is_none() {
                            "unexpected end of data"
                        } else if (194..=244).contains(&data[end]) {
                            "invalid continuation byte"
                        } else {
                            "invalid start byte"
                        };
                        invalid(&mut out, policy, "utf-8", data, end, offset, why)?;
                    }
                }
            }
        }
        "latin-1" => out.extend(bytes.iter().map(|&b| b as char)),
        "ascii" => {
            for (i, &c) in bytes.iter().enumerate() {
                if c < 128 {
                    out.push(c as char)
                } else {
                    invalid(
                        &mut out,
                        policy,
                        codec,
                        bytes,
                        i,
                        i + 1,
                        "ordinal not in range(128)",
                    )?
                }
            }
        }
        _ if is_cjk(codec) => return Ok(decode_cjk(codec, bytes, policy, true)?.0),
        _ if single(codec).is_some() => {
            let table = single(codec).unwrap();
            for (i, &b) in bytes.iter().enumerate() {
                let n = b as usize * 2;
                let cp = u16::from_le_bytes([table[n], table[n + 1]]);
                if cp == 0xfffe {
                    invalid(
                        &mut out,
                        policy,
                        "charmap",
                        bytes,
                        i,
                        i + 1,
                        "character maps to <undefined>",
                    )?
                } else {
                    out.push(char::from_u32(cp.into()).unwrap())
                }
            }
        }
        _ => {
            let width = if codec.starts_with("utf-16") { 2 } else { 4 };
            let mut be = codec.ends_with("be");
            let mut i = 0;
            if matches!(codec, "utf-16" | "utf-32") {
                let (big, little) = if width == 2 {
                    (&[254, 255][..], &[255, 254][..])
                } else {
                    (&[0, 0, 254, 255][..], &[255, 254, 0, 0][..])
                };
                if bytes.starts_with(big) {
                    be = true;
                    i = width;
                } else if bytes.starts_with(little) {
                    i = width;
                }
            }
            let unit = |i| {
                let x = [bytes[i], bytes[i + 1]];
                if be {
                    u16::from_be_bytes(x)
                } else {
                    u16::from_le_bytes(x)
                }
            };
            while i + width <= bytes.len() {
                let first = i;
                let ch = if width == 2 {
                    let hi = unit(i);
                    i += 2;
                    if (0xd800..=0xdbff).contains(&hi)
                        && i + 2 <= bytes.len()
                        && (0xdc00..=0xdfff).contains(&unit(i))
                    {
                        let lo = unit(i);
                        i += 2;
                        0x10000 + (((hi - 0xd800) as u32) << 10) + (lo - 0xdc00) as u32
                    } else {
                        hi as u32
                    }
                } else {
                    let raw = bytes[i..i + 4].try_into().unwrap();
                    i += 4;
                    if be {
                        u32::from_be_bytes(raw)
                    } else {
                        u32::from_le_bytes(raw)
                    }
                };
                if ch <= 0x10ffff && (!pytext::surrogate(ch) || policy == "surrogatepass") {
                    pytext::push(&mut out, ch)
                } else {
                    let reason = match ch {
                        0xd800..=0xdfff if width == 4 => {
                            "code point in surrogate code point range(0xd800, 0xe000)"
                        }
                        0xd800..=0xdbff if i + 2 > bytes.len() => {
                            i = bytes.len();
                            "unexpected end of data"
                        }
                        0xd800..=0xdbff => "illegal UTF-16 surrogate",
                        0xdc00..=0xdfff => "illegal encoding",
                        _ => "code point not in range(0x110000)",
                    };
                    let name = match (width, be) {
                        (2, true) => "utf-16-be",
                        (2, false) => "utf-16-le",
                        (_, true) => "utf-32-be",
                        _ => "utf-32-le",
                    };
                    invalid(&mut out, policy, name, bytes, first, i, reason)?
                }
            }
            if i < bytes.len() {
                invalid(
                    &mut out,
                    policy,
                    codec,
                    bytes,
                    i,
                    bytes.len(),
                    "truncated data",
                )?
            }
        }
    }
    Ok(out)
}

fn legacy_encode(codec: &str, text: &str, policy: &str) -> Py<Vec<u8>> {
    encode_chunk(codec, text, policy, true, cjk::initial(codec, true)).map(|r| r.0)
}
pub fn encode_chunk(
    codec: &str,
    text: &str,
    policy: &str,
    final_chunk: bool,
    bits: u64,
) -> Py<(Vec<u8>, usize, u64)> {
    let mut state = cjk::State(bits);
    let stateful = cjk::stateful(codec);
    let table = single(codec);
    let limit = match codec {
        "ascii" => 128,
        "latin-1" => 256,
        _ => 0,
    };
    let encode = |ch: char, out: &mut Vec<u8>| -> Option<()> {
        if limit != 0 {
            if ch as u32 >= limit {
                return None;
            }
            out.push(ch as u8);
            return Some(());
        }
        if let Some(t) = table {
            if ch == '\u{fffe}' {
                return None;
            }
            let key = u16::try_from(ch as u32).ok()?.to_le_bytes();
            let ascii = ch as usize * 2;
            let index = if ch.is_ascii()
                && !matches!(codec, "mac-arabic" | "mac-farsi")
                && t[ascii..ascii + 2] == key
            {
                ch as usize
            } else {
                t.as_chunks::<2>().0.iter().rposition(|k| *k == key)?
            };
            out.push(index as u8);
            return Some(());
        }
        cjk::encode(codec, ch, out)
    };
    let mut out = Vec::with_capacity(text.len());
    let mut consumed = 0;
    let mut points = pytext::points(text).enumerate().peekable();
    while let Some((i, cp)) = points.next() {
        let next = points.peek().map(|p| p.1);
        let pairable = is_cjk(codec) && cjk::pair_start(codec, cp);
        if pairable && next.is_none() && !final_chunk {
            break;
        }
        consumed = i + 1;
        if stateful {
            if let Some(count) = state.encode(codec, cp, next, &mut out) {
                if count == 2 {
                    points.next();
                    consumed += 1
                }
                continue;
            }
        } else {
            if pairable
                && let Some(second) = next
                && cjk::encode_pair(codec, cp, second, &mut out)
            {
                points.next();
                consumed += 1;
                continue;
            }
            if let Some(c) = char::from_u32(cp)
                && encode(c, &mut out).is_some()
            {
                continue;
            }
        }
        if policy == "surrogateescape" && (0xdc80..=0xdcff).contains(&cp) {
            out.push(cp as u8);
            continue;
        }
        let replacement = match policy {
            "ignore" => continue,
            "replace" => String::from("?"),
            "namereplace" | "backslashreplace" => {
                if policy == "namereplace"
                    && let Some(name) = char::from_u32(cp).and_then(pyaot_unicode::name)
                {
                    format!("\\N{{{name}}}")
                } else if cp < 256 {
                    format!("\\x{cp:02x}")
                } else if cp < 65536 {
                    format!("\\u{cp:04x}")
                } else {
                    format!("\\U{cp:08x}")
                }
            }
            "xmlcharrefreplace" => format!("&#{cp};"),
            "strict" | "surrogatepass" | "surrogateescape" => {
                let n = if is_cjk(codec) {
                    1
                } else {
                    pytext::points(text)
                        .skip(i)
                        .take_while(|c| {
                            char::from_u32(*c)
                                .and_then(|c| encode(c, &mut vec![]))
                                .is_none()
                        })
                        .count()
                };
                let reason = if limit != 0 {
                    format!("ordinal not in range({limit})")
                } else if table.is_some() {
                    "character maps to <undefined>".to_string()
                } else {
                    "illegal multibyte sequence".to_string()
                };
                return Err(failure(
                    false,
                    if table.is_some() { "charmap" } else { codec },
                    V::str(text),
                    i,
                    i + n,
                    &reason,
                ));
            }
            _ => return Err(handler(policy)),
        };
        for x in replacement.chars() {
            let converted = if stateful {
                state.encode(codec, x as u32, None, &mut out).is_some()
            } else {
                encode(x, &mut out).is_some()
            };
            if !converted {
                return Err(failure(
                    false,
                    codec,
                    V::str(text),
                    i,
                    i + 1,
                    "unencodable replacement",
                ));
            }
        }
    }
    if stateful && final_chunk {
        state.finish(codec, &mut out)
    }
    Ok((out, consumed, state.0))
}
pub fn decode_cjk(
    codec: &str,
    bytes: &[u8],
    policy: &str,
    final_chunk: bool,
) -> Py<(String, usize)> {
    decode_chunk(
        codec,
        bytes,
        policy,
        final_chunk,
        cjk::initial(codec, false),
    )
    .map(|(s, n, _)| (s, n))
}
pub fn decode_chunk(
    codec: &str,
    bytes: &[u8],
    policy: &str,
    final_chunk: bool,
    bits: u64,
) -> Py<(String, usize, u64)> {
    use cjk::Unit::*;
    let mut state = cjk::State(bits);
    let stateful = cjk::stateful(codec);
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let unit = if stateful {
            match state.read(codec, &bytes[i..]) {
                cjk::Step::Text(unit) => unit,
                cjk::Step::Switch(n) => {
                    i += n;
                    continue;
                }
                cjk::Step::Error(n) => {
                    invalid(
                        &mut out,
                        policy,
                        codec,
                        bytes,
                        i,
                        i + n,
                        "illegal multibyte sequence",
                    )?;
                    i += n;
                    continue;
                }
            }
        } else {
            cjk::unit(codec, &bytes[i..])
        };
        match unit {
            Char(ch, len) => {
                pytext::push(&mut out, ch as u32);
                i += len
            }
            Pair(a, b, len) => {
                pytext::push(&mut out, a as u32);
                pytext::push(&mut out, b as u32);
                i += len
            }
            Incomplete if !final_chunk => break,
            Incomplete => {
                invalid(
                    &mut out,
                    policy,
                    codec,
                    bytes,
                    i,
                    bytes.len(),
                    "incomplete multibyte sequence",
                )?;
                i = bytes.len()
            }
            Invalid => {
                invalid(
                    &mut out,
                    policy,
                    codec,
                    bytes,
                    i,
                    i + 1,
                    "illegal multibyte sequence",
                )?;
                i += 1
            }
        }
    }
    Ok((out, i, state.0))
}

pub fn needed_unit(codec: &str, data: &[u8]) -> usize {
    if data.is_empty() {
        return 1;
    }
    if is_cjk(codec) {
        return match cjk::unit(codec, data) {
            cjk::Unit::Incomplete => data.len() + 1,
            cjk::Unit::Invalid => 1,
            cjk::Unit::Char(_, n) | cjk::Unit::Pair(_, _, n) => n,
        };
    }
    if codec.starts_with("utf-16") {
        if data.len() < 2 {
            return 2;
        }
        let high = if codec.ends_with("be") { 1 } else { 0 };
        if (216..=219).contains(&data[1 - high])
            && (data.len() < 4 || (220..=223).contains(&data[3 - high]))
        {
            return 4;
        }
        return 2;
    }
    if codec.starts_with("utf-32") {
        return 4;
    }
    if codec == "utf-8" {
        let n = match data[0] {
            194..=223 => 2,
            224..=239 => 3,
            240..=244 => 4,
            _ => 1,
        };
        if let Err(e) = std::str::from_utf8(data)
            && let Some(k) = e.error_len()
        {
            return k;
        }
        return n;
    }
    1
}
