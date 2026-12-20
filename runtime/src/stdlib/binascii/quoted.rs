//! MIME quoted-printable. Only a final space/tab in text needs escaping.
fn hex(byte: u8) -> [u8; 3] {
    const DIGITS: &[u8] = b"0123456789ABCDEF";
    [
        b'=',
        DIGITS[(byte >> 4) as usize],
        DIGITS[(byte & 15) as usize],
    ]
}
pub(super) fn decode(bytes: &[u8], header: bool) -> Vec<u8> {
    let mut result = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        i += 1;
        match byte {
            b'_' if header => result.push(b' '),
            b'=' => match bytes.get(i) {
                None => break,
                Some(b'\n') => i += 1,
                Some(b'\r') => {
                    while i < bytes.len() && bytes[i] != b'\n' {
                        i += 1
                    }
                    i += 1;
                }
                Some(b'=') => {
                    result.push(b'=');
                    i += 1
                }
                Some(&a) => {
                    if let Some(hi) = char::from(a).to_digit(16)
                        && let Some(lo) = bytes.get(i + 1).and_then(|c| char::from(*c).to_digit(16))
                    {
                        result.push((hi * 16 + lo) as u8);
                        i += 2;
                    } else {
                        result.push(b'=')
                    }
                }
            },
            b => result.push(b),
        }
    }
    result
}
pub(super) fn encode(bytes: &[u8], tabs: bool, text: bool, header: bool) -> Vec<u8> {
    let crlf = bytes
        .iter()
        .position(|c| *c == b'\n')
        .is_some_and(|i| i != 0 && bytes[i - 1] == b'\r');
    let eol: &[u8] = if crlf { b"\r\n" } else { b"\n" };
    let mut out = Vec::new();
    let mut col = 0;
    for (i, &c) in bytes.iter().enumerate() {
        let next = bytes.get(i + 1);
        if text && c == b'\r' && next == Some(&b'\n') {
            continue;
        }
        if text && c == b'\n' {
            if col > 0 && matches!(out.last(), Some(b' ' | b'\t')) {
                let last = out.pop().unwrap();
                out.extend_from_slice(&hex(last));
            }
            out.extend_from_slice(eol);
            col = 0;
            continue;
        }
        let quote = match c {
            b'=' | 127..=255 => true,
            b'_' if header => true,
            b'\t' | b' ' => tabs || next.is_none(),
            b'\r' | b'\n' => !text,
            0..=31 => true,
            b'.' => col == 0 && matches!(next, None | Some(b'\n' | b'\r' | 0)),
            _ => false,
        };
        if (quote && col + 3 >= 76)
            || (!quote && col + 1 >= 76 && !matches!(next, None | Some(b'\n' | b'\r')))
        {
            out.push(b'=');
            out.extend_from_slice(eol);
            col = 0;
        }
        if quote {
            out.extend_from_slice(&hex(c));
            col += 3
        } else {
            out.push(if header && c == b' ' { b'_' } else { c });
            col += 1
        }
    }
    out
}
