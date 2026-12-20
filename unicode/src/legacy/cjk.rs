//! Stateless legacy encodings. Names, row offsets and ranges come from the
//! same release as the source standard library. All data is little endian.
use super::tables::*;

pub(super) fn map(offset: usize, key: u16) -> Option<u16> {
    let [hi, lo] = key.to_be_bytes();
    let row = offset + hi as usize * 4;
    let word = |at: usize| u16::from_le_bytes([DATA[at], DATA[at + 1]]);
    if lo < DATA[row + 2] || lo > DATA[row + 3] {
        return None;
    }
    let pos = word(row) as usize + (lo - DATA[row + 2]) as usize;
    let val = word(offset + 1024 + 2 * pos);
    (val != u16::MAX).then_some(val)
}

pub(super) const CHO: &[u8] = &[
    0xa1, 0xa2, 0xa4, 0xa7, 0xa8, 0xa9, 0xb1, 0xb2, 0xb3, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xbb,
    0xbc, 0xbd, 0xbe,
];
pub(super) const JONG: &[u8] = &[
    0xd4, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa9, 0xaa, 0xab, 0xac, 0xad, 0xae, 0xaf, 0xb0,
    0xb1, 0xb2, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xba, 0xbb, 0xbc, 0xbd, 0xbe,
];

pub fn is_cjk(codec: &str) -> bool {
    super::stateful(codec)
        || super::extended::supported(codec)
        || matches!(
            codec,
            "gbk"
                | "gb2312"
                | "gb18030"
                | "big5"
                | "cp950"
                | "shift_jis"
                | "cp932"
                | "euc_jp"
                | "euc_kr"
                | "cp949"
        )
}
fn gb_range(c: u32, out: &mut Vec<u8>) -> Option<()> {
    let n = if c >= 65536 {
        c - 65536 + 189000
    } else {
        let index = GB18030.partition_point(|r| r.0 <= c).checked_sub(1)?;
        let &(lo, hi, start) = GB18030.get(index)?;
        if c > hi {
            return None;
        }
        start + (c - lo)
    };
    out.extend([
        0x81 + (n / 12600) as u8,
        0x30 + ((n / 1260) % 10) as u8,
        0x81 + ((n / 10) % 126) as u8,
        0x30 + (n % 10) as u8,
    ]);
    Some(())
}
fn common(n: u16) -> u16 {
    if n < 0x8000 { n | 0x8080 } else { n }
}
pub(super) fn sjis(hi: u8, lo: u8) -> u16 {
    u16::from_be_bytes([
        hi + if hi < 31 { 0x81 } else { 0xc1 },
        lo + if lo < 63 { 0x40 } else { 0x41 },
    ])
}
pub fn encode(codec: &str, ch: char, out: &mut Vec<u8>) -> Option<()> {
    let c = ch as u32;
    if super::extended::supported(codec) {
        return super::extended::encode(codec, c, out);
    }
    if c < 128 {
        out.push(c as u8);
        return Some(());
    }
    if c > 65535 {
        return if codec == "gb18030" {
            gb_range(c, out)
        } else {
            None
        };
    }
    let c = c as u16;
    let one = |out: &mut Vec<u8>, b: u8| {
        out.push(b);
        Some(())
    };
    let pair = match codec {
        "gb2312" => map(GBCOMMON_ENC, c).filter(|&n| n < 0x8000)? | 0x8080,
        "gbk" | "gb18030" => {
            let pair = match c {
                0x2014 => Some(0xa1aa),
                0x2015 => Some(0xa844),
                0x00b7 => Some(0xa1a4),
                0x30fb => None,
                _ => map(GBCOMMON_ENC, c).map(common),
            };
            if codec == "gb18030" {
                match pair.or_else(|| map(GB18030EXT_ENC, c)) {
                    Some(n) => n,
                    None => return gb_range(c.into(), out),
                }
            } else {
                pair?
            }
        }
        "big5" => map(BIG5_ENC, c)?,
        "cp950" => map(CP950EXT_ENC, c).or_else(|| map(BIG5_ENC, c))?,
        "cp949" | "euc_kr" => {
            let n = map(CP949_ENC, c)?;
            if codec == "euc_kr" && n >= 0x8000 {
                if !(0xac00..=0xd7a3).contains(&c) {
                    return None;
                }
                let index = (c - 0xac00) as usize;
                out.extend([
                    0xa4,
                    0xd4,
                    0xa4,
                    CHO[index / 588],
                    0xa4,
                    0xbf + ((index / 28) % 21) as u8,
                    0xa4,
                    JONG[index % 28],
                ]);
                return Some(());
            }
            common(n)
        }
        "shift_jis" | "cp932" | "euc_jp" => {
            if (0xff61..=0xff9f).contains(&c) {
                if codec == "euc_jp" {
                    out.push(0x8e);
                }
                return one(out, (c - 0xfec0) as u8);
            }
            if codec == "cp932" {
                match c {
                    128 => return one(out, 128),
                    0xf8f0 => return one(out, 0xa0),
                    0xf8f1..=0xf8f3 => return one(out, 0xfd + (c - 0xf8f1) as u8),
                    0xe000..=0xe757 => {
                        let p = c - 0xe000;
                        out.extend(sjis(47 + (p / 188) as u8, (p % 188) as u8).to_be_bytes());
                        return Some(());
                    }
                    _ => {}
                }
                if let Some(p) = map(CP932EXT_ENC, c) {
                    out.extend(p.to_be_bytes());
                    return Some(());
                }
            } else if c == 0xa5 || c == 0x203e {
                return one(out, if c == 0xa5 { 0x5c } else { 0x7e });
            }
            let jis = map(JISXCOMMON_ENC, c)
                .or_else(|| (codec != "cp932" && c == 0xff3c).then_some(0x2140))?;
            if codec == "euc_jp" {
                if jis >= 0x8000 {
                    out.push(0x8f);
                }
                jis | 0x8080
            } else {
                if jis >= 0x8000 {
                    return None;
                }
                let [a, b] = jis.to_be_bytes();
                let x = a.checked_sub(0x21)?;
                sjis(x / 2, 94 * (x % 2) + b.checked_sub(0x21)?)
            }
        }
        _ => return None,
    };
    out.extend(pair.to_be_bytes());
    Some(())
}
pub enum Unit {
    Char(char, usize),
    Pair(char, char, usize),
    Incomplete,
    Invalid,
}
pub fn unit(codec: &str, data: &[u8]) -> Unit {
    use Unit::*;
    if super::extended::supported(codec) {
        return super::extended::unit(codec, data);
    }
    let Some(&a) = data.first() else {
        return Incomplete;
    };
    if a < 128 {
        return Char(a as char, 1);
    }
    let make = |n: u32, size| char::from_u32(n).map_or(Invalid, |c| Char(c, size));
    if codec == "shift_jis" || codec == "cp932" {
        if (0xa1..=0xdf).contains(&a) {
            return make(a as u32 + 0xfec0, 1);
        }
        if codec == "cp932" {
            match a {
                128 => return make(128, 1),
                0xa0 => return make(0xf8f0, 1),
                0xfd..=0xff => return make(0xf8f1 + (a - 0xfd) as u32, 1),
                _ => {}
            }
        } else if !matches!(a,0x81..=0x9f|0xe0..=0xea) {
            return Invalid;
        }
    }
    let Some(&b) = data.get(1) else {
        return Incomplete;
    };
    let p = u16::from_be_bytes([a, b]);
    let jis = p ^ 0x8080;
    let mut len = 2;
    let result = match codec {
        "gb2312" => map(GB2312_DEC, jis),
        "gb18030" if b.is_ascii_digit() => {
            if data.len() < 4 {
                return Incomplete;
            }
            let (c, d) = (data[2], data[3]);
            if !(0x81..=0xfe).contains(&a) || !(0x81..=0xfe).contains(&c) || !d.is_ascii_digit() {
                return Invalid;
            }
            let n = (a as u32 - 129) * 12600
                + (b as u32 - 48) * 1260
                + (c as u32 - 129) * 10
                + (d as u32 - 48);
            if n >= 189000 {
                return make(n - 189000 + 65536, 4);
            }
            let i = GB18030.partition_point(|r| r.2 <= n);
            if let Some(&(lo, hi, start)) = GB18030.get(i - 1)
                && n - start <= hi - lo
            {
                return make(n - start + lo, 4);
            }
            return Invalid;
        }
        "gbk" | "gb18030" => match p {
            0xa1aa => Some(0x2014),
            0xa844 => Some(0x2015),
            0xa1a4 => Some(0x00b7),
            _ => map(GB2312_DEC, jis)
                .or_else(|| map(GBKEXT_DEC, p))
                .or_else(|| {
                    if codec == "gb18030" {
                        map(GB18030EXT_DEC, p)
                    } else {
                        None
                    }
                }),
        },
        "big5" => map(BIG5_DEC, p),
        "cp950" => map(CP950EXT_DEC, p).or_else(|| map(BIG5_DEC, p)),
        "cp949" => map(KSX1001_DEC, jis).or_else(|| map(CP949EXT_DEC, p)),
        "euc_kr" if p == 0xa4d4 => {
            if data.len() < 8 {
                return Incomplete;
            }
            let [0xa4, x, 0xa4, mid, 0xa4, y] = data[2..8] else {
                return Invalid;
            };
            let Some(cho) = CHO.iter().position(|&v| v == x) else {
                return Invalid;
            };
            let Some(jong) = JONG.iter().position(|&v| v == y) else {
                return Invalid;
            };
            if !(0xbf..=0xd3).contains(&mid) {
                return Invalid;
            }
            return make(
                (0xac00 + 588 * cho + 28 * (mid - 0xbf) as usize + jong) as u32,
                8,
            );
        }
        "euc_kr" => map(KSX1001_DEC, jis),
        "euc_jp" => match a {
            0x8e if (0xa1..=0xdf).contains(&b) => Some(0xfec0 + b as u16),
            0x8f => {
                let Some(&d) = data.get(2) else {
                    return Incomplete;
                };
                len = 3;
                map(JISX0212_DEC, u16::from_be_bytes([b, d]) ^ 0x8080)
            }
            _ if jis == 0x2140 => Some(0xff3c),
            _ => map(JISX0208_DEC, jis),
        },
        "cp932" | "shift_jis" => {
            if codec == "cp932"
                && let Some(c) = map(CP932EXT_DEC, p)
            {
                return make(c.into(), 2);
            }
            let y = match b {
                0x40..=0x7e => b - 0x40,
                0x80..=0xfc => b - 0x41,
                _ => return Invalid,
            };
            let x = match a {
                0x81..=0x9f => a - 0x81,
                0xe0..=0xea => a - 0xc1,
                0xf0..=0xf9 if codec == "cp932" => {
                    return make(0xe000 + 188 * (a - 0xf0) as u32 + y as u32, 2);
                }
                _ => return Invalid,
            };
            let code = u16::from_be_bytes([2 * x + y / 94 + 0x21, y % 94 + 0x21]);
            if code == 0x2140 && codec == "shift_jis" {
                Some(0xff3c)
            } else {
                map(JISX0208_DEC, code)
            }
        }
        _ => None,
    };
    result.map_or(Invalid, |n| make(n.into(), len))
}
