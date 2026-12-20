use super::*;

fn wrap(data: Vec<u8>, width: usize, unit: usize) -> Vec<u8> {
    if width == 0 || data.is_empty() {
        return data;
    }
    let n = width.max(unit) / unit * unit;
    let mut result = vec![];
    for line in data.chunks(n) {
        if !result.is_empty() {
            result.push(b'\n')
        }
        result.extend_from_slice(line);
    }
    result
}
fn alphabet_map(alphabet: &[u8]) -> Py<[u8; 256]> {
    let mut table = [u8::MAX; 256];
    for (i, &key) in alphabet.iter().enumerate() {
        table[key as usize] = i as u8;
    }
    Ok(table)
}

pub fn encode(
    bytes: &[u8],
    alphabet: &[u8],
    padded: bool,
    width: usize,
    newline: bool,
) -> Py<Vec<u8>> {
    alphabet_map(alphabet)?;
    let bits = alphabet.len().trailing_zeros();
    let unit = if bits == 6 { 4 } else { 8 };
    let mask = (1 << bits) - 1;
    let mut output = vec![];
    let mut carry = 0u32;
    let mut held = 0;
    for &byte in bytes {
        carry = (carry << 8) | u32::from(byte);
        held += 8;
        while held >= bits {
            held -= bits;
            output.push(alphabet[((carry >> held) & mask) as usize]);
        }
    }
    if held != 0 {
        output.push(alphabet[((carry << (bits - held)) & mask) as usize])
    }
    if padded {
        output.resize(output.len().next_multiple_of(unit), b'=')
    }
    let mut data = wrap(output, width, unit);
    if newline {
        data.push(b'\n')
    }
    Ok(data)
}
pub fn decode(
    bytes: &[u8],
    alphabet: &[u8],
    padded: bool,
    strict: bool,
    ignore: &[u8],
    canonical: bool,
) -> Py<Vec<u8>> {
    let map = alphabet_map(alphabet)?;
    let bits = alphabet.len().trailing_zeros();
    let unit = if bits == 6 { 4 } else { 8 };
    let mut output = vec![];
    let mut carry = 0u32;
    let mut held = 0;
    let mut count = 0usize;
    let mut pad = 0usize;
    let check_padding = strict && !ignore.contains(&b'=');
    for &byte in bytes {
        // An ignored '=' can still supply required terminal padding. A
        // subsequent data digit turns earlier ignored padding into noise.
        if padded && byte == b'=' {
            pad += 1;
            let pos = count % unit;
            if !check_padding || pos != 0 && held < bits && pos + pad <= unit {
                continue;
            }
            if held >= bits {
                break;
            }
            return Err(bad(if count == 0 {
                "Leading padding not allowed"
            } else {
                "Excess padding not allowed"
            }));
        }
        let index = map[byte as usize];
        if index == u8::MAX {
            if !strict || ignore.contains(&byte) {
                continue;
            }
            return Err(bad(if byte == b'=' {
                "Padding not allowed"
            } else if bits == 6 {
                "Only base64 data is allowed"
            } else {
                "Only base32 data is allowed"
            }));
        }
        if pad > 0 && check_padding {
            return Err(bad(if count % unit + pad == unit {
                "Excess data after padding"
            } else {
                "Discontinuous padding not allowed"
            }));
        }
        pad = 0;
        carry = (carry << bits) | u32::from(index);
        held += bits;
        count += 1;
        if held >= 8 {
            held -= 8;
            output.push((carry >> held) as u8);
        }
    }
    if held >= bits {
        let invalid = if bits == 6 { "1" } else { "1, 3, or 6" };
        return Err(bad(&format!(
            "Invalid base{}-encoded string: number of data characters ({count}) cannot be {invalid} more than a multiple of {unit}",
            alphabet.len()
        )));
    }
    if padded && !count.is_multiple_of(unit) && pad < unit - count % unit {
        return Err(bad("Incorrect padding"));
    }
    if canonical && carry & ((1 << held) - 1) != 0 {
        return Err(bad("Non-zero padding bits"));
    }
    Ok(output)
}

fn encode85_group(group: &[u8], alphabet: &[u8]) -> [u8; 5] {
    let mut word = [0; 4];
    word[..group.len()].copy_from_slice(group);
    let mut n = u32::from_be_bytes(word);
    let mut digits = [0; 5];
    for d in digits.iter_mut().rev() {
        *d = alphabet[(n % 85) as usize];
        n /= 85
    }
    digits
}
pub fn encode85(
    bytes: &[u8],
    alphabet: &[u8],
    ascii: bool,
    fold: bool,
    pad: bool,
    adobe: bool,
    width: usize,
) -> Py<Vec<u8>> {
    alphabet_map(alphabet)?;
    let mut output = vec![];
    if adobe {
        output.extend_from_slice(b"<~")
    }
    for group in bytes.chunks(4) {
        if ascii && (group.len() == 4 || pad) && group.iter().all(|c| *c == 0) {
            output.push(b'z')
        } else if ascii && fold && group == b"    " {
            output.push(b'y')
        } else {
            let digits = encode85_group(group, alphabet);
            output.extend_from_slice(&digits[..if pad { 5 } else { group.len() + 1 }]);
        }
    }
    let width = if adobe && width != 0 {
        width.max(2)
    } else {
        width
    };
    let suffix_break =
        adobe && width != 0 && (output.len() % width == 0 || output.len() % width + 2 > width);
    let mut encoded = wrap(output, width, if ascii { 1 } else { 5 });
    if adobe {
        if suffix_break {
            encoded.push(b'\n')
        }
        encoded.extend_from_slice(b"~>")
    }
    Ok(encoded)
}
pub fn decode85(
    bytes: &[u8],
    alphabet: &[u8],
    ascii: bool,
    fold: bool,
    adobe: bool,
    ignore: &[u8],
    canonical: bool,
) -> Py<Vec<u8>> {
    let map = alphabet_map(alphabet)?;
    let input = if adobe {
        let data = bytes
            .strip_suffix(b"~>")
            .ok_or_else(|| bad("Ascii85 encoded byte sequences must end with b'~>'"))?;
        data.strip_prefix(b"<~").unwrap_or(data)
    } else {
        bytes
    };
    let mut word = 0u64;
    let mut digits = Vec::with_capacity(5);
    let mut output = vec![];
    let overflow = |start: usize| {
        if ascii {
            bad("Ascii85 overflow")
        } else {
            bad(&format!("Base85 overflow in hunk starting at byte {start}"))
        }
    };
    let mut group_start = 0;
    for (pos, &c) in input.iter().enumerate() {
        if ascii && (c == b'z' || fold && c == b'y') {
            if !digits.is_empty() {
                return Err(bad(&format!("'{}' inside Ascii85 5-tuple", char::from(c))));
            }
            output.extend_from_slice(if c == b'z' { &[0; 4] } else { b"    " });
            continue;
        }
        let index = map[c as usize];
        if index == u8::MAX {
            if ignore.contains(&c) {
                continue;
            }
            return Err(if ascii {
                bad(&format!("Non-Ascii85 digit found: {}", char::from(c)))
            } else {
                bad(&format!("bad Base85 character at position {pos}"))
            });
        }
        if digits.is_empty() {
            group_start = pos
        }
        word = word * 85 + u64::from(index);
        digits.push(c);
        if digits.len() == 5 {
            let n = u32::try_from(word).map_err(|_| overflow(group_start))?;
            if canonical && ascii && (n == 0 || fold && n == 0x20202020) {
                return Err(bad("non-canonical base85"));
            }
            output.extend_from_slice(&n.to_be_bytes());
            digits.clear();
            word = 0;
        }
    }
    if !digits.is_empty() {
        for _ in digits.len()..5 {
            word = word * 85 + 84
        }
        let n = u32::try_from(word)
            .map_err(|_| overflow(group_start))?
            .to_be_bytes();
        if digits.len() == 1 {
            return Err(bad(if ascii {
                "Incomplete Ascii85 group"
            } else {
                "Incomplete Base85 group"
            }));
        }
        let last = &n[..digits.len() - 1];
        if canonical && !encode85_group(last, alphabet).starts_with(&digits) {
            return Err(bad("non-canonical base85"));
        }
        output.extend_from_slice(last);
    }
    Ok(output)
}
