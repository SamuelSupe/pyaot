//! Encoding for strings containing lone surrogates or escaped private scalars.
use super::*;

fn emit(out: &mut Vec<u8>, code: u32, width: usize, be: bool) {
    if width == 4 {
        out.extend(if be {
            code.to_be_bytes()
        } else {
            code.to_le_bytes()
        });
    } else if width == 2 {
        let mut push = |u: u16| out.extend(if be { u.to_be_bytes() } else { u.to_le_bytes() });
        if code <= 0xffff {
            push(code as u16)
        } else {
            let n = code - 0x10000;
            push(0xd800 + (n >> 10) as u16);
            push(0xdc00 + (n & 0x3ff) as u16);
        }
    } else if pytext::surrogate(code) {
        out.extend([
            0xed,
            0x80 | ((code >> 6) & 63) as u8,
            0x80 | (code & 63) as u8,
        ]);
    } else {
        out.extend(
            char::from_u32(code)
                .unwrap()
                .encode_utf8(&mut [0; 4])
                .as_bytes(),
        )
    }
}

pub fn encode(s: &str, name: &str, policy: &str) -> Py<Vec<u8>> {
    let width = if name.starts_with("utf-8") {
        1
    } else if name.starts_with("utf-16") {
        2
    } else {
        4
    };
    let be = name.ends_with("-be");
    let mut out = Vec::with_capacity(s.len());
    if matches!(name, "utf-8-sig" | "utf-16" | "utf-32") {
        emit(&mut out, 0xfeff, width, be)
    }
    let mut it = pytext::points(s).enumerate().peekable();
    while let Some((start, cp)) = it.next() {
        if !pytext::surrogate(cp) || policy == "surrogatepass" {
            emit(&mut out, cp, width, be);
            continue;
        }
        if policy == "surrogateescape" && width == 1 && (0xdc80..=0xdcff).contains(&cp) {
            out.push(cp as u8);
            continue;
        }
        let replacement = match policy {
            "replace" => String::from("?"),
            "ignore" => continue,
            "backslashreplace" | "namereplace" => pytext::escaped(cp),
            "xmlcharrefreplace" => format!("&#{cp};"),
            "strict" | "surrogateescape" => {
                let mut end = start + 1;
                if width == 1 {
                    while it.next_if(|&(_, c)| pytext::surrogate(c)).is_some() {
                        end += 1;
                    }
                }
                return Err(failure(
                    false,
                    if width == 1 { "utf-8" } else { name },
                    V::str(s),
                    start,
                    end,
                    "surrogates not allowed",
                ));
            }
            _ => return Err(handler(policy)),
        };
        for ch in replacement.bytes() {
            emit(&mut out, ch as u32, width, be);
        }
    }
    Ok(out)
}
