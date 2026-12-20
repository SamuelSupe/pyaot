//! Emit the defined scalar and byte mappings for an independent oracle comparison.
use pyaot_unicode::legacy::{self, Unit};
use std::io::{self, Write};
fn main() -> io::Result<()> {
    let name = std::env::args().nth(1).expect("codec name");
    let codec = legacy::lookup(&name.replace('_', "")).expect("unknown codec");
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut data = Vec::with_capacity(4);
    for cp in 0..=0x10ffffu32 {
        let Some(ch) = char::from_u32(cp) else {
            continue;
        };
        data.clear();
        let defined = if legacy::stateful(codec) {
            let mut state = legacy::State(legacy::initial(codec, true));
            let success = state.encode(codec, cp, None, &mut data).is_some();
            if success {
                state.finish(codec, &mut data)
            }
            success
        } else {
            legacy::encode(codec, ch, &mut data).is_some()
        };
        if defined {
            write!(&mut out, "E {cp:x} ")?;
            for b in &data {
                write!(&mut out, "{b:02x}")?
            }
            writeln!(&mut out)?;
        }
    }
    if legacy::stateful(codec) {
        return stateful(codec, &mut out);
    }
    let mut check = |b: &[u8]| -> io::Result<bool> {
        let (x, y) = match legacy::unit(codec, b) {
            Unit::Char(c, n) if n == b.len() => (c, None),
            Unit::Pair(a, z, n) if n == b.len() => (a, Some(z)),
            _ => return Ok(false),
        };
        write!(out, "D ")?;
        for item in b {
            write!(out, "{item:02x}")?
        }
        write!(out, " {:x}", x as u32)?;
        if let Some(y) = y {
            write!(out, " {:x}", y as u32)?;
            data.clear();
            assert!(legacy::encode_pair(codec, x as u32, y as u32, &mut data));
            assert_eq!(data, b);
        }
        writeln!(out)?;
        Ok(true)
    };
    for hi in 0..=255u8 {
        if check(&[hi])? {
            continue;
        }
        for lo in 0..=255u8 {
            if hi == 0x8f && codec.starts_with("euc_j") {
                for third in 0..=255u8 {
                    check(&[hi, lo, third])?;
                }
            } else if codec == "gb18030" && (0x81..=0xfe).contains(&hi) && lo.is_ascii_digit() {
                for third in 0x81..=0xfe {
                    for d in b'0'..=b'9' {
                        check(&[hi, lo, third, d])?;
                    }
                }
            } else {
                check(&[hi, lo])?;
            }
        }
    }
    out.flush()
}

fn stateful(codec: &str, out: &mut impl Write) -> io::Result<()> {
    use legacy::Step;
    let mut check = |raw: &[u8]| -> io::Result<()> {
        let mut state = legacy::State(legacy::initial(codec, false));
        let mut p = 0;
        let mut text = String::new();
        while p < raw.len() {
            p += match state.read(codec, &raw[p..]) {
                Step::Text(Unit::Char(c, n)) => {
                    text.push(c);
                    n
                }
                Step::Text(Unit::Pair(a, b, n)) => {
                    text.push(a);
                    text.push(b);
                    n
                }
                Step::Switch(n) => n,
                _ => return Ok(()),
            };
        }
        if !text.is_empty() {
            write!(out, "D ")?;
            for item in raw {
                write!(out, "{item:02x}")?
            }
            for c in text.chars() {
                write!(out, " {:x}", c as u32)?
            }
            writeln!(out)?;
        }
        Ok(())
    };
    for byte in 0..=255 {
        check(&[byte])?
    }
    let prefixes: &[&[u8]] = match codec {
        "hz" => {
            check(b"~~")?;
            &[b"~{"]
        }
        "iso2022_kr" => &[b"\x1b$)C\x0e"],
        _ => {
            for prefix in [
                b"\x1b(J".as_slice(),
                b"\x1b(I",
                b"\x1b.A\x1bN",
                b"\x1b.F\x1bN",
            ] {
                for byte in 32..128 {
                    check(&[prefix, &[byte]].concat())?
                }
            }
            &[
                b"\x1b$B", b"\x1b$@", b"\x1b$A", b"\x1b$(C", b"\x1b$(D", b"\x1b$(O", b"\x1b$(P",
                b"\x1b$(Q",
            ]
        }
    };
    for prefix in prefixes {
        for a in 33..127 {
            for b in 33..127 {
                check(&[*prefix, &[a, b]].concat())?
            }
        }
    }
    out.flush()
}
