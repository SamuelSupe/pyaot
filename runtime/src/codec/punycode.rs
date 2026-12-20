//! RFC 3492 bootstring for the Python punycode codec. IDNA policy (normalization,
//! label length and character repertoire) is separate from this conversion.
use super::*;

fn adapt(delta: u64, first: bool, len: u64) -> u64 {
    let mut d = delta / if first { 700 } else { 2 };
    d += d / len;
    let mut k = 0;
    while d > 455 {
        d /= 35;
        k += 36
    }
    k + 36 * d / (d + 38)
}
fn threshold(k: u64, bias: u64) -> u64 {
    k.saturating_sub(bias).clamp(1, 26)
}
const DIGITS: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";

pub fn encode(text: &str) -> Py<Vec<u8>> {
    let mut result: Vec<_> = text.bytes().filter(u8::is_ascii).collect();
    let basic = result.len();
    if basic != 0 {
        result.push(b'-')
    }
    let points = pytext::points(text).map(u64::from).collect::<Vec<_>>();
    let mut done = basic;
    let mut n = 128;
    let mut delta = 0u64;
    let mut bias = 72;
    while done < points.len() {
        let next = *points.iter().filter(|&&v| v >= n).min().unwrap();
        delta = (next - n)
            .checked_mul(done as u64 + 1)
            .and_then(|x| delta.checked_add(x))
            .ok_or_else(|| overflow("punycode input too large"))?;
        n = next;
        for &c in &points {
            if c < n {
                delta += 1
            }
            if c != n {
                continue;
            }
            let mut q = delta;
            let mut k = 36;
            loop {
                let t = threshold(k, bias);
                if q < t {
                    break;
                }
                result.push(DIGITS[(t + (q - t) % (36 - t)) as usize]);
                q = (q - t) / (36 - t);
                k += 36;
            }
            result.push(DIGITS[q as usize]);
            bias = adapt(delta, done == basic, done as u64 + 1);
            delta = 0;
            done += 1;
        }
        delta += 1;
        n += 1;
    }
    Ok(result)
}
pub fn decode(data: &[u8], policy: &str) -> Py<String> {
    if !matches!(policy, "strict" | "replace" | "ignore") {
        return Err(err(
            "UnicodeError",
            format!("Unsupported error handling: {policy}"),
        ));
    }
    let error = |at: usize, why: &str| {
        failure(
            true,
            "punycode",
            V::bytes(data.to_vec()),
            at,
            at.saturating_add(1),
            why,
        )
    };
    let mut chars = Vec::new();
    let mut pos = 0;
    if let Some(split) = data.iter().rposition(|&b| b == b'-') {
        for (i, &b) in data[..split].iter().enumerate() {
            if b < 128 {
                chars.push(b as u32)
            } else if policy == "replace" {
                chars.push(0xfffd)
            } else if policy == "strict" {
                return Err(failure(
                    true,
                    "ascii",
                    V::bytes(data.to_vec()),
                    i,
                    i + 1,
                    "ordinal not in range(128)",
                ));
            }
        }
        pos = split + 1;
    }
    let mut bias = 72;
    let mut index = 0u64;
    let mut point = 128u64;
    let mut first = true;
    'outer: while pos < data.len() {
        let prev = index;
        let mut scale = 1u64;
        let mut k = 36;
        loop {
            let Some(&b) = data.get(pos) else {
                if policy != "strict" {
                    break 'outer;
                }
                return Err(error(pos, "incomplete punycode string"));
            };
            let digit = match b {
                b'a'..=b'z' => b - b'a',
                b'A'..=b'Z' => b - b'A',
                b'0'..=b'9' => b - b'0' + 26,
                _ => {
                    if policy != "strict" {
                        break 'outer;
                    }
                    return Err(error(pos, &format!("Invalid extended code point '{b}'")));
                }
            } as u64;
            pos += 1;
            index = index.saturating_add(scale.saturating_mul(digit));
            let t = threshold(k, bias);
            if digit < t {
                break;
            }
            scale = scale.saturating_mul(36 - t);
            k += 36;
        }
        let len = chars.len() as u64 + 1;
        point = point.saturating_add(index / len);
        let ch = if point <= 0x10ffff {
            point as u32
        } else if policy == "strict" {
            return Err(error(pos - 1, &format!("Invalid character U+{point:x}")));
        } else {
            point = 63;
            63
        };
        bias = adapt(index - prev, first, len);
        first = false;
        index %= len;
        chars.insert(index as usize, ch);
        index += 1;
    }
    Ok(pytext::from_points(chars))
}
