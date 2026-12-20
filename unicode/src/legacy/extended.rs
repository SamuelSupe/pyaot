//! Stateless East Asian mappings with multi-scalar characters and plane shifts.
//! Row tables and revision exceptions follow CPython 3.15.3's cjkcodecs (PSF-2.0).
use super::cjk::{CHO, JONG, Unit, map, sjis};
use super::tables::*;
use Unit::{Char, Incomplete, Invalid, Pair};

pub(super) fn supported(codec: &str) -> bool {
    matches!(
        codec,
        "big5hkscs"
            | "johab"
            | "shift_jisx0213"
            | "shift_jis_2004"
            | "euc_jisx0213"
            | "euc_jis_2004"
    )
}
fn character(cp: u32, width: usize) -> Unit {
    char::from_u32(cp).map_or(Invalid, |ch| Char(ch, width))
}
const HK_PAIRS: [(u32, u16); 4] = [
    (0xca0304, 0x8862),
    (0xca030c, 0x8864),
    (0xea0304, 0x88a3),
    (0xea030c, 0x88a5),
];

fn hong_kong(key: u16) -> Unit {
    if !matches!(key, 0xc6a1..=0xc8ff)
        && let Some(bmp) = map(BIG5_DEC, key)
    {
        return character(bmp.into(), 2);
    }
    if let Some((pair, _)) = HK_PAIRS.iter().find(|p| p.1 == key) {
        return expand(*pair, 2);
    }
    let Some(cp) = map(BIG5HKSCS_DEC, key) else {
        return Invalid;
    };
    let (origin, hints) = match key {
        0x8740..=0xa0fe => (0x8740u16, HINT_8740),
        0xc6a1..=0xc8fe => (0xc6a1, HINT_C6A1),
        0xf9d6..=0xfefe => (0xf9d6, HINT_F9D6),
        _ => return Invalid,
    };
    let linear = |k: u16| usize::from(k >> 8) * 191 + usize::from(k & 255);
    let bit = linear(key) - linear(origin);
    let plane = if hints
        .get(bit / 8)
        .is_some_and(|v| v & (1 << (bit % 8)) != 0)
    {
        0x20000
    } else {
        0
    };
    character(plane | u32::from(cp), 2)
}

fn johab_from(cp: u16) -> Option<u16> {
    match cp {
        0xac00..=0xd7a3 => {
            let s = usize::from(cp - 0xac00);
            Some(
                0x8000
                    | (U2JOHABIDX_CHOSEONG[s / 588] << 10)
                    | (U2JOHABIDX_JUNGSEONG[(s / 28) % 21] << 5)
                    | U2JOHABIDX_JONGSEONG[s % 28],
            )
        }
        0x3131..=0x3163 => Some(U2JOHABJAMO[(cp - 0x3131) as usize]),
        _ => {
            let code = map(CP949_ENC, cp)?;
            let row = code >> 8;
            let col = code & 255;
            if !matches!(row,0x21..=0x2c|0x4a..=0x7d) || !(0x21..=0x7e).contains(&col) {
                return None;
            }
            let r = row - 0x21 + if row < 0x4a { 0x1b2 } else { 0x197 };
            let d = 94 * (r % 2) + col - 0x21;
            Some(((r / 2) << 8) | (d + if d < 0x4e { 0x31 } else { 0x43 }))
        }
    }
}

fn johab_to(key: u16) -> Option<u16> {
    let [hi, lo] = key.to_be_bytes();
    if hi < 0xd8 {
        let l = (key >> 10) & 31;
        let v = (key >> 5) & 31;
        let t = key & 31;
        let pos = |s: &[u16], v| s.iter().position(|x| *x == v).map(|n| n as u16);
        let ti = pos(U2JOHABIDX_JONGSEONG, t)?;
        return match (l, v, t) {
            (1, 2, 1) => Some(0x3000),
            (1, 2, _) => Some(0x3090 + u16::from(JONG[ti as usize])),
            (1, _, 1) => Some(0x314f + pos(U2JOHABIDX_JUNGSEONG, v)?),
            (_, 2, 1) => Some(0x3090 + u16::from(CHO[pos(U2JOHABIDX_CHOSEONG, l)? as usize])),
            (1, _, _) | (_, 2, _) => None,
            _ => Some(
                0xac00
                    + 588 * pos(U2JOHABIDX_CHOSEONG, l)?
                    + 28 * pos(U2JOHABIDX_JUNGSEONG, v)?
                    + ti,
            ),
        };
    }
    if !matches!(hi,0xd9..=0xde|0xe0..=0xf9)
        || !matches!(lo,0x31..=0x7e|0x91..=0xfe)
        || hi == 0xda && (0xa1..=0xd3).contains(&lo)
    {
        return None;
    }
    let base = 2 * u16::from(hi) - if hi < 0xe0 { 0x1b2 } else { 0x197 };
    let index = u16::from(lo) - if lo < 0x91 { 0x31 } else { 0x43 };
    map(
        KSX1001_DEC,
        ((base + index / 94 + 0x21) << 8) | (index % 94 + 0x21),
    )
}

fn jis_family(codec: &str) -> bool {
    matches!(
        codec,
        "shift_jisx0213"
            | "shift_jis_2004"
            | "euc_jisx0213"
            | "euc_jis_2004"
            | "iso2022_jp_3"
            | "iso2022_jp_2004"
    )
}
fn jis_shift(codec: &str) -> bool {
    codec.starts_with("shift_")
}
fn older(codec: &str) -> bool {
    codec.ends_with("0213") || codec.ends_with("_3")
}

pub fn pair_start(codec: &str, cp: u32) -> bool {
    if codec == "big5hkscs" {
        matches!(cp, 0xca | 0xea)
    } else {
        jis_family(codec) && cp < 65536 && map(JISX0213_BMP_ENC, cp as u16) == Some(0xfffe)
    }
}

pub fn pair_code(codec: &str, first: u32, second: u32) -> Option<u16> {
    if first > 65535 || second == 0 || second > 65535 {
        return None;
    }
    let pair = (first << 16) | second;
    let entries = if codec == "big5hkscs" {
        &HK_PAIRS[..]
    } else if jis_family(codec) {
        JIS_PAIRS
    } else {
        return None;
    };
    entries.iter().find(|x| x.0 == pair).map(|p| p.1)
}
pub fn encode_pair(codec: &str, first: u32, second: u32, out: &mut Vec<u8>) -> bool {
    let Some(code) = pair_code(codec, first, second) else {
        return false;
    };
    if codec == "big5hkscs" {
        out.extend(code.to_be_bytes())
    } else {
        write_jis(codec, code, out)
    }
    true
}

fn expand(pair: u32, width: usize) -> Unit {
    match (char::from_u32(pair >> 16), char::from_u32(pair & 65535)) {
        (Some(a), Some(b)) => Pair(a, b, width),
        _ => Invalid,
    }
}

pub fn jis_from(codec: &str, cp: u32) -> Option<u16> {
    if older(codec) {
        match cp {
            0x9b1c | 0x4ff1 | 0x525d | 0x541e | 0x5653 | 0x59f8 | 0x5c5b | 0x5e77 | 0x7626
            | 0x7e6b | 0x20b9f => return None,
            0x9b1d => return Some(0xfd3b),
            _ => {}
        }
    }
    if cp >> 16 == 2 {
        return map(JISX0213_EMP_ENC, cp as u16);
    }
    let bmp = u16::try_from(cp).ok()?;
    match map(JISX0213_BMP_ENC, bmp) {
        Some(0xfffe) => JIS_PAIRS.iter().find(|p| p.0 == (cp << 16)).map(|p| p.1),
        Some(code) => Some(code),
        None => {
            let common = map(JISXCOMMON_ENC, bmp);
            if jis_shift(codec) || codec.starts_with("iso2022") {
                common.filter(|n| *n < 0x8000)
            } else {
                common.or(match bmp {
                    0xff3c => Some(0x2140),
                    0xff5e => Some(0x2232),
                    _ => None,
                })
            }
        }
    }
}

pub fn jis_to(codec: &str, code: u16, width: usize) -> Unit {
    if older(codec) {
        match code {
            0x2e21 | 0x2f7e | 0x4f54 | 0x4f7e | 0x7427 | 0x7e7a..=0x7e7e => return Invalid,
            // ISO-2022-JP-3 uses the unmodified 2004 decoder for plane 2,
            // even though its encoder accepts only the earlier spelling.
            0xfd3b if codec != "iso2022_jp_3" => return character(0x9b1d, width),
            _ => {}
        }
    }
    let euc = codec.starts_with("euc");
    if code & 0x8000 != 0 {
        let key = code & 0x7fff;
        if let Some(cp) = map(JISX0213_2_BMP_DEC, key) {
            return character(cp.into(), width);
        }
        if let Some(cp) = map(JISX0213_2_EMP_DEC, key) {
            return character(0x20000 | u32::from(cp), width);
        }
        if euc && let Some(cp) = map(JISX0212_DEC, key) {
            return character(cp.into(), width);
        }
    } else {
        if euc && code == 0x2140 {
            return character(0xff3c, width);
        }
        if euc && code == 0x2232 {
            return character(0xff5e, width);
        }
        if let Some(cp) = map(JISX0208_DEC, code).or_else(|| map(JISX0213_1_BMP_DEC, code)) {
            return character(cp.into(), width);
        }
        if let Some(cp) = map(JISX0213_1_EMP_DEC, code) {
            return character(0x20000 | u32::from(cp), width);
        }
        if let Some(p) = JIS_PAIRS.iter().find(|p| p.1 == code && p.0 & 65535 != 0) {
            return expand(p.0, width);
        }
    }
    Invalid
}

fn write_jis(codec: &str, code: u16, out: &mut Vec<u8>) {
    if jis_shift(codec) {
        let [row, col] = code.to_be_bytes();
        let index = match row {
            0xee..=0xfe => row - 0x87,
            0xac..=0xed | 0xa8 => row - 0x49,
            0xa1..=0xab => row - 0x43,
            _ => row - 0x21,
        };
        out.extend(sjis(index / 2, col - 0x21 + 94 * (index % 2)).to_be_bytes())
    } else {
        if code & 0x8000 != 0 {
            out.push(0x8f)
        }
        out.extend((code | 0x8080).to_be_bytes())
    }
}

pub(super) fn encode(codec: &str, cp: u32, out: &mut Vec<u8>) -> Option<()> {
    let shift = jis_shift(codec);
    if cp < 128 && (!shift || !matches!(cp, 92 | 126)) {
        out.push(cp as u8);
        return Some(());
    }
    let bmp = cp as u16;
    let code = match codec {
        "big5hkscs" => match cp {
            0xca => 0x8866,
            0xea => 0x88a7,
            0..=65535 => map(BIG5HKSCS_BMP_ENC, bmp).or_else(|| map(BIG5_ENC, bmp))?,
            0x20000..=0x2ffff => map(BIG5HKSCS_NONBMP_ENC, bmp)?,
            _ => return None,
        },
        "johab" => johab_from(u16::try_from(cp).ok()?)?,
        _ => {
            if (0xff61..=0xff9f).contains(&cp) {
                if !shift {
                    out.push(0x8e)
                }
                out.push((cp - 0xfec0) as u8);
            } else if shift && matches!(cp, 0xa5 | 0x203e) {
                out.push(if cp == 0xa5 { 0x5c } else { 0x7e })
            } else {
                write_jis(codec, jis_from(codec, cp)?, out);
            }
            return Some(());
        }
    };
    out.extend(code.to_be_bytes());
    Some(())
}

pub(super) fn unit(codec: &str, data: &[u8]) -> Unit {
    let Some(&a) = data.first() else {
        return Incomplete;
    };
    let shift = jis_shift(codec);
    if shift {
        if a == 0x5c {
            return Char('¥', 1);
        }
        if a == 0x7e {
            return Char('‾', 1);
        }
        if (0xa1..=0xdf).contains(&a) {
            return character(u32::from(a) + 0xfec0, 1);
        }
        if a >= 128 && !matches!(a,0x81..=0x9f|0xe0..=0xfc) {
            return Invalid;
        }
    }
    if a < 128 {
        return Char(a as char, 1);
    }
    let Some(&b) = data.get(1) else {
        return Incomplete;
    };
    let pair = u16::from_be_bytes([a, b]);
    match codec {
        "big5hkscs" => hong_kong(pair),
        "johab" => johab_to(pair).map_or(Invalid, |cp| character(cp.into(), 2)),
        _ if shift => {
            let ix = match b {
                0x40..=0x7e => b - 0x40,
                0x80..=0xfc => b - 0x41,
                _ => return Invalid,
            };
            let n = 2 * (if a < 0xe0 { a - 0x81 } else { a - 0xc1 }) + ix / 94;
            let row = match n {
                0..=0x5d => n + 0x21,
                0x67.. => n + 0x87,
                0x63..=0x66 | 0x5f => n + 0x49,
                _ => n + 0x43,
            };
            jis_to(codec, u16::from_be_bytes([row, ix % 94 + 0x21]), 2)
        }
        _ if a == 0x8e => {
            if (0xa1..=0xdf).contains(&b) {
                character(0xfec0 + u32::from(b), 2)
            } else {
                Invalid
            }
        }
        _ if a == 0x8f => {
            let Some(&c) = data.get(2) else {
                return Incomplete;
            };
            if b < 0x80 || c < 0x80 {
                return Invalid;
            }
            jis_to(codec, u16::from_be_bytes([b, c ^ 0x80]), 3)
        }
        _ => jis_to(codec, pair ^ 0x8080, 2),
    }
}
