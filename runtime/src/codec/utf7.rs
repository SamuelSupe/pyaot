//! RFC 2152 shifted UTF-16 units, including the incremental decoder boundary.
//! A partial shift is replayed from '+' when the next block arrives.
use super::*;
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn digit(byte: u8) -> Option<u32> {
    Some(match byte {
        b'A'..=b'Z' => byte - b'A',
        b'a'..=b'z' => byte - b'a' + 26,
        b'0'..=b'9' => byte - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    } as u32)
}
pub(super) fn encode(text: &str) -> Vec<u8> {
    let mut output = Vec::with_capacity(text.len());
    let (mut packed, mut bits, mut shift) = (0u32, 0, false);
    for ch in pytext::points(text) {
        if ch == 43 && !shift {
            output.extend_from_slice(b"+-");
            continue;
        }
        if matches!(ch,9|10|13|32..=42|44..=91|93..=125) {
            if shift {
                if bits > 0 {
                    output.push(B64[((packed << (6 - bits)) & 63) as usize]);
                }
                if digit(ch as u8).is_some() || ch == 45 {
                    output.push(b'-')
                }
                shift = false;
                bits = 0;
            }
            output.push(ch as u8);
            continue;
        }
        if !shift {
            output.push(b'+');
            shift = true;
        }
        let mut unit = |code: u32| {
            packed = (packed << 16) | code;
            bits += 16;
            while bits >= 6 {
                bits -= 6;
                output.push(B64[((packed >> bits) & 63) as usize]);
            }
        };
        if ch <= 65535 {
            unit(ch)
        } else {
            unit(0xd800 + ((ch - 65536) >> 10));
            unit(0xdc00 + (ch & 1023))
        }
    }
    if shift {
        if bits > 0 {
            output.push(B64[((packed << (6 - bits)) & 63) as usize]);
        }
        output.push(b'-');
    }
    output
}
pub fn decode_utf7(bytes: &[u8], policy: &str, final_chunk: bool) -> Py<(String, usize)> {
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let begin = i;
        let b = bytes[i];
        i += 1;
        if b != b'+' {
            if b.is_ascii() {
                out.push(b as char)
            } else {
                invalid(
                    &mut out,
                    policy,
                    "utf7",
                    bytes,
                    begin,
                    i,
                    "unexpected special character",
                )?
            }
            continue;
        }
        if bytes.get(i) == Some(&b'-') {
            i += 1;
            out.push('+');
            continue;
        }
        let rewind = out.len();
        let (mut packed, mut bits, mut pending) = (0u32, 0, None::<u32>);
        while let Some(d) = bytes.get(i).copied().and_then(digit) {
            i += 1;
            packed = (packed << 6) | d;
            bits += 6;
            if bits >= 16 {
                bits -= 16;
                let cp = (packed >> bits) & 0xffff;
                if let Some(high) = pending.take() {
                    if (0xdc00..=0xdfff).contains(&cp) {
                        pytext::push(&mut out, 65536 + ((high - 0xd800) << 10) + cp - 0xdc00);
                        continue;
                    }
                    pytext::push(&mut out, high);
                }
                if (0xd800..=0xdbff).contains(&cp) {
                    pending = Some(cp)
                } else {
                    pytext::push(&mut out, cp)
                }
            }
        }
        if i == bytes.len() && !final_chunk {
            out.truncate(rewind);
            i = begin;
            break;
        }
        let padding = packed & ((1 << bits) - 1);
        let reason = if i == bytes.len() {
            (pending.is_some() || bits >= 6 || padding != 0)
                .then_some("unterminated shift sequence")
        } else if i == begin + 1 {
            Some("ill-formed sequence")
        } else if bits >= 6 {
            Some("partial character in shift sequence")
        } else if padding != 0 {
            Some("non-zero padding bits in shift sequence")
        } else {
            None
        };
        if let Some(why) = reason {
            i = (i + 1).min(bytes.len());
            invalid(&mut out, policy, "utf7", bytes, begin, i, why)?;
        } else {
            if let Some(high) = pending
                && bytes.get(i).is_none_or(|b| b.is_ascii())
            {
                pytext::push(&mut out, high);
            }
            if bytes.get(i) == Some(&b'-') {
                i += 1;
            }
        }
    }
    Ok((out, i))
}
