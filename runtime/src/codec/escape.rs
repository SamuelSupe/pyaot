//! The raw codec treats all bytes as Latin-1 except an unpaired slash introducing u/U.
use super::*;

pub fn encode(text: &str, codec: &str) -> Vec<u8> {
    let raw = codec == "raw-unicode-escape";
    let mut out = Vec::with_capacity(text.len());
    for cp in pytext::points(text) {
        if cp > 255 {
            out.extend(pytext::escaped(cp).as_bytes());
            continue;
        }
        let ch = char::from_u32(cp).unwrap();
        match ch {
            c if raw && c as u32 <= 255 => out.push(c as u8),
            '\\' => out.extend(b"\\\\"),
            '\n' => out.extend(b"\\n"),
            '\t' => out.extend(b"\\t"),
            '\r' => out.extend(b"\\r"),
            ' '..='~' => out.push(ch as u8),
            _ => out.extend(convert::escaped(ch).as_bytes()),
        }
    }
    out
}

pub fn decode_escape(
    codec: &str,
    bytes: &[u8],
    policy: &str,
    final_chunk: bool,
) -> Py<(String, usize)> {
    let raw = codec == "raw-unicode-escape";
    let name = if raw {
        "rawunicodeescape"
    } else {
        "unicodeescape"
    };
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let start = i;
        i += 1;
        if b != b'\\' {
            out.push(b as char);
            continue;
        }
        let Some(&kind) = bytes.get(i) else {
            if !final_chunk {
                return Ok((out, start));
            }
            if raw {
                out.push('\\')
            } else {
                invalid(
                    &mut out,
                    policy,
                    name,
                    bytes,
                    start,
                    i,
                    "\\ at end of string",
                )?
            }
            break;
        };
        i += 1;
        if raw && !matches!(kind, b'u' | b'U') {
            out.push('\\');
            out.push(kind as char);
            continue;
        }
        match kind {
            b'u' | b'U' | b'x' => {
                let (n, reason) = match kind {
                    b'u' => (4, "truncated \\uXXXX escape"),
                    b'U' => (8, "truncated \\UXXXXXXXX escape"),
                    _ => (2, "truncated \\xXX escape"),
                };
                let end = i + n;
                let mut code = 0u32;
                while i < end {
                    let Some(nibble) = bytes.get(i).and_then(|b| (*b as char).to_digit(16)) else {
                        break;
                    };
                    code = (code << 4) | nibble;
                    i += 1;
                }
                if i < end {
                    if !final_chunk && i == bytes.len() {
                        return Ok((out, start));
                    }
                    invalid(&mut out, policy, name, bytes, start, i, reason)?;
                } else if code <= 0x10ffff {
                    pytext::push(&mut out, code)
                } else {
                    invalid(
                        &mut out,
                        policy,
                        name,
                        bytes,
                        start,
                        i,
                        if raw {
                            "\\Uxxxxxxxx out of range"
                        } else {
                            "illegal Unicode character"
                        },
                    )?
                }
            }
            b'N' => {
                let mut reason = "malformed \\N character escape";
                if bytes.get(i) == Some(&b'{') {
                    i += 1;
                    let from = i;
                    while i < bytes.len() && bytes[i] != b'}' {
                        i += 1
                    }
                    if i < bytes.len() && i > from {
                        let word = &bytes[from..i];
                        i += 1;
                        if let Some(s) = std::str::from_utf8(word)
                            .ok()
                            .and_then(pyaot_unicode::lookup)
                            && s.chars().count() == 1
                        {
                            out.push_str(&s);
                            continue;
                        }
                        reason = "unknown Unicode character name";
                    }
                }
                if !final_chunk && i == bytes.len() && reason.starts_with("malformed") {
                    return Ok((out, start));
                }
                invalid(&mut out, policy, name, bytes, start, i, reason)?;
            }
            b'0'..=b'7' => {
                let mut code = (kind - b'0') as u32;
                while i - start < 4 && matches!(bytes.get(i), Some(b'0'..=b'7')) {
                    code = code * 8 + (bytes[i] - b'0') as u32;
                    i += 1;
                }
                out.push(char::from_u32(code).unwrap());
            }
            b'\n' => {}
            b'\\' | b'"' | b'\'' => out.push(kind as char),
            b'a' => out.push('\x07'),
            b'b' => out.push('\x08'),
            b't' => out.push('\t'),
            b'n' => out.push('\n'),
            b'v' => out.push('\x0b'),
            b'f' => out.push('\x0c'),
            b'r' => out.push('\r'),
            _ => {
                out.push('\\');
                out.push(kind as char);
            }
        }
    }
    Ok((out, i))
}
