//! HZ and ISO-2022 selection, switching, and incremental decoding.
//! The state word matches the five active bytes used by CPython 3.15.3
//! cjkcodecs. A partial escape sequence remains with the input buffer.
use super::{Unit, cjk::map, extended, tables::*};
use Unit::{Char, Incomplete, Invalid};

const ESC: u8 = 27;
const SO: u8 = 14;
const SI: u8 = 15;
const ASCII: u8 = b'B';
const DBCS: u8 = 0x80;
const JIS: u8 = DBCS | b'B';
const KR: u8 = DBCS | b'C';
const GB: u8 = DBCS | b'A';
const JIS_212: u8 = DBCS | b'D';
const JIS_2000: u8 = DBCS | b'O';
const JIS_2004: u8 = DBCS | b'Q';
const JIS_PLANE2: u8 = DBCS | b'P';
const JIS_OLD: u8 = DBCS | b'@';
const SHIFT: u64 = 1 << 32;
const PASS: u64 = 2 << 32;

pub fn stateful(codec: &str) -> bool {
    codec == "hz" || codec.starts_with("iso2022_")
}
pub fn initial(codec: &str, encoder: bool) -> u64 {
    if !codec.starts_with("iso2022_") {
        0
    } else if encoder {
        0x4242
    } else {
        0x424242
    }
}
#[derive(Clone, Copy)]
pub struct State(pub u64);
pub enum Step {
    Text(Unit),
    Switch(usize),
    Error(usize),
}

fn jp3(codec: &str) -> bool {
    matches!(codec, "iso2022_jp_3" | "iso2022_jp_2004")
}
fn supports(codec: &str, slot: usize, mark: u8) -> bool {
    if slot == 2 {
        return codec == "iso2022_jp_2" && matches!(mark, b'A' | b'F');
    }
    if slot == 1 {
        return codec == "iso2022_kr" && mark == KR;
    }
    if mark == ASCII {
        return true;
    }
    if codec == "iso2022_kr" {
        return false;
    }
    match mark {
        JIS => true,
        b'J' | JIS_OLD => !jp3(codec),
        b'I' => codec == "iso2022_jp_ext",
        JIS_212 => matches!(codec, "iso2022_jp_1" | "iso2022_jp_2" | "iso2022_jp_ext"),
        KR | GB => codec == "iso2022_jp_2",
        JIS_2000 => codec == "iso2022_jp_3",
        JIS_2004 => codec == "iso2022_jp_2004",
        JIS_PLANE2 => jp3(codec),
        _ => false,
    }
}
fn first_plane(codec: &str) -> u8 {
    if codec == "iso2022_jp_3" {
        JIS_2000
    } else {
        JIS_2004
    }
}
fn designate(codec: &str, cp: u32, second: Option<u32>) -> Option<(u8, u16, usize)> {
    if jp3(codec)
        && let Some(next) = second
        && let Some(code) = extended::pair_code(codec, cp, next)
    {
        return Some((first_plane(codec), code, 2));
    }
    if let Ok(c) = u16::try_from(cp) {
        if codec != "iso2022_kr" {
            if c == 0xff3c {
                return Some((JIS, 0x2140, 1));
            }
            if let Some(jis) = map(JISXCOMMON_ENC, c) {
                if jis < 0x8000 {
                    return Some((JIS, jis, 1));
                }
                if supports(codec, 0, JIS_212) {
                    return Some((JIS_212, jis & 0x7fff, 1));
                }
            }
        }
        if matches!(codec, "iso2022_kr" | "iso2022_jp_2")
            && let Some(k) = map(CP949_ENC, c)
            && k < 0x8000
        {
            return Some((KR, k, 1));
        }
        if codec == "iso2022_jp_2"
            && let Some(g) = map(GBCOMMON_ENC, c)
            && g < 0x8000
        {
            return Some((GB, g, 1));
        }
        if supports(codec, 0, b'J') && matches!(cp, 0xa5 | 0x203e) {
            return Some((b'J', if cp == 0xa5 { 0x5c } else { 0x7e }, 1));
        }
        if supports(codec, 0, b'I') && (0xff61..=0xff9f).contains(&c) {
            return Some((b'I', c - 0xff40, 1));
        }
    }
    if jp3(codec) {
        let code = extended::jis_from(codec, cp)?;
        let mark = if code & 0x8000 == 0 {
            first_plane(codec)
        } else {
            JIS_PLANE2
        };
        return Some((mark, code & 0x7fff, 1));
    }
    None
}

impl State {
    fn slot(&self, n: usize) -> u8 {
        (self.0 >> (n * 8)) as u8
    }
    fn set(&mut self, n: usize, v: u8) {
        self.0 = (self.0 & !(255 << (n * 8))) | (u64::from(v) << (n * 8))
    }
    fn shift_in(&mut self, out: &mut Vec<u8>) {
        if self.0 & SHIFT != 0 {
            out.push(SI);
            self.0 &= !SHIFT
        }
    }
    fn select(&mut self, mark: u8, out: &mut Vec<u8>) {
        if self.slot(0) == mark {
            return;
        }
        if mark == JIS {
            out.extend_from_slice(b"\x1b$B")
        } else if mark & DBCS != 0 {
            out.extend([ESC, b'$', b'(', mark & 0x7f])
        } else {
            out.extend([ESC, b'(', mark])
        }
        self.set(0, mark);
    }
    pub fn finish(&mut self, codec: &str, out: &mut Vec<u8>) {
        if codec == "hz" {
            if self.0 != 0 {
                out.extend_from_slice(b"~}")
            }
        } else {
            self.shift_in(out);
            self.select(ASCII, out);
        }
        self.0 = initial(codec, true);
    }
    pub fn encode(
        &mut self,
        codec: &str,
        cp: u32,
        next: Option<u32>,
        out: &mut Vec<u8>,
    ) -> Option<usize> {
        if codec == "hz" {
            if cp < 128 {
                if self.0 != 0 {
                    out.extend_from_slice(b"~}");
                    self.0 = 0
                }
                if cp == 126 {
                    out.push(b'~')
                }
                out.push(cp as u8);
            } else {
                let gb = map(GBCOMMON_ENC, u16::try_from(cp).ok()?).filter(|v| *v < 0x8000)?;
                if self.0 == 0 {
                    out.extend_from_slice(b"~{");
                    self.0 = 1
                }
                out.extend(gb.to_be_bytes());
            }
            return Some(1);
        }
        if cp < 128 {
            self.select(ASCII, out);
            self.shift_in(out);
            out.push(cp as u8);
            return Some(1);
        }
        let (mark, word, count) = designate(codec, cp, next)?;
        if codec == "iso2022_kr" {
            if self.slot(1) != KR {
                out.extend_from_slice(b"\x1b$)C");
                self.set(1, KR)
            }
            if self.0 & SHIFT == 0 {
                out.push(SO);
                self.0 |= SHIFT
            }
        } else {
            self.shift_in(out);
            self.select(mark, out);
        }
        if mark & DBCS != 0 {
            out.push((word >> 8) as u8)
        }
        out.push(word as u8);
        Some(count)
    }
    fn hz(&mut self, bytes: &[u8]) -> Step {
        let a = bytes[0];
        if a == b'~' {
            return match bytes.get(1) {
                None => Step::Text(Incomplete),
                Some(b'~') if self.0 == 0 => Step::Text(Char('~', 2)),
                Some(b'{') if self.0 == 0 => {
                    self.0 = 1;
                    Step::Switch(2)
                }
                Some(b'\n') if self.0 == 0 => Step::Switch(2),
                Some(b'}') if self.0 != 0 => {
                    self.0 = 0;
                    Step::Switch(2)
                }
                _ => Step::Error(1),
            };
        }
        if a >= 128 {
            return Step::Error(1);
        }
        if self.0 == 0 {
            return Step::Text(Char(a.into(), 1));
        }
        let Some(&b) = bytes.get(1) else {
            return Step::Text(Incomplete);
        };
        match map(GB2312_DEC, u16::from_be_bytes([a, b])).and_then(|cp| char::from_u32(cp.into())) {
            Some(c) => Step::Text(Char(c, 2)),
            None => Step::Error(1),
        }
    }
    fn escape(&mut self, codec: &str, buf: &[u8]) -> Step {
        let Some(&next) = buf.get(1) else {
            return Step::Text(Incomplete);
        };
        if next == b'N' && codec == "iso2022_jp_2" {
            let Some(&v) = buf.get(2) else {
                return Step::Text(Incomplete);
            };
            let ch = match self.slot(2) {
                ASCII if v < 128 => Some(char::from(v)),
                b'A' if v < 128 => Some(char::from(v + 128)),
                b'F' => greek(v ^ 128),
                _ => None,
            };
            return ch.map_or(Step::Error(3), |c| Step::Text(Char(c, 3)));
        }
        if !matches!(next, b'(' | b')' | b'$' | b'.' | b'&') {
            self.0 |= PASS;
            return Step::Text(Char(ESC.into(), 1));
        }
        let mut pos = 1;
        while pos < 16 {
            let Some(&b) = buf.get(pos) else {
                return Step::Text(Incomplete);
            };
            if b.is_ascii_uppercase() || b == b'@' {
                break;
            }
            if codec != "iso2022_kr" && b == b'&' && buf.get(pos + 1) == Some(&b'@') {
                pos += 2
            }
            pos += 1;
        }
        if pos >= 16 {
            return Step::Error(1);
        }
        let n = pos + 1;
        let (slot, mark) = match &buf[..n] {
            [ESC, b'$', m] => (0, *m | DBCS),
            [ESC, b'(', m] => (0, *m),
            [ESC, b')', m] => (1, *m),
            [ESC, b'.', m] if codec == "iso2022_jp_2" => (2, *m),
            [ESC, b'$', b'(', m] => (0, *m | DBCS),
            [ESC, b'$', b')', m] => (1, *m | DBCS),
            [ESC, b'&', b'@', ESC, b'$', b'B'] if codec != "iso2022_kr" => (0, JIS),
            _ => return Step::Error(n),
        };
        if !supports(codec, slot, mark) {
            return Step::Error(n);
        }
        self.set(slot, mark);
        Step::Switch(n)
    }
    pub fn read(&mut self, codec: &str, buf: &[u8]) -> Step {
        let Some(&b) = buf.first() else {
            return Step::Text(Incomplete);
        };
        if codec == "hz" {
            return self.hz(buf);
        }
        if self.0 & PASS != 0 {
            if b.is_ascii_uppercase() || b == b'@' {
                self.0 &= !PASS
            }
            return Step::Text(Char(b.into(), 1));
        }
        match b {
            ESC => return self.escape(codec, buf),
            SI | SO if codec == "iso2022_kr" => {
                if b == SI {
                    self.0 &= !SHIFT
                } else {
                    self.0 |= SHIFT
                }
                return Step::Switch(1);
            }
            b'\n' => self.0 &= !SHIFT,
            128.. => return Step::Error(1),
            _ => {}
        }
        let slot = usize::from(self.0 & SHIFT != 0);
        let mark = self.slot(slot);
        if b < 32 || mark == ASCII {
            return Step::Text(Char(b.into(), 1));
        }
        if !supports(codec, slot, mark) {
            return Step::Error(1);
        }
        if mark == b'J' {
            return Step::Text(Char(
                match b {
                    0x5c => '¥',
                    0x7e => '‾',
                    _ => b.into(),
                },
                1,
            ));
        }
        if mark == b'I' {
            if !(0x21..=0x5f).contains(&b) {
                return Step::Error(1);
            }
            return Step::Text(Char(char::from_u32(0xff40 + u32::from(b)).unwrap(), 1));
        }
        let Some(&c) = buf.get(1) else {
            return Step::Text(Incomplete);
        };
        let pair = u16::from_be_bytes([b, c]);
        let cp = match mark {
            JIS | JIS_OLD | JIS_2000 | JIS_2004 if pair == 0x2140 => Some(0xff3c),
            JIS | JIS_OLD => map(JISX0208_DEC, pair),
            JIS_212 => map(JISX0212_DEC, pair),
            KR => map(KSX1001_DEC, pair),
            GB => map(GB2312_DEC, pair),
            JIS_2000 | JIS_2004 | JIS_PLANE2 => {
                let key = if mark == JIS_PLANE2 {
                    pair | 0x8000
                } else {
                    pair
                };
                return match extended::jis_to(codec, key, 2) {
                    Invalid => Step::Error(2),
                    other => Step::Text(other),
                };
            }
            _ => None,
        };
        cp.and_then(|cp| char::from_u32(cp.into()))
            .map_or(Step::Error(2), |ch| Step::Text(Char(ch, 2)))
    }
}

// ISO-2022-JP-2 refers to the original Greek repertoire of ISO 8859-7.
fn greek(x: u8) -> Option<char> {
    let cp = if x < 0xa0 || x < 0xc0 && (0x288f3bc9u32 & (1 << (x - 0xa0))) != 0 {
        x.into()
    } else if (0xb4..=0xfe).contains(&x) && (x >= 0xd4 || (0xbffffd77u32 & (1 << (x - 0xb4))) != 0)
    {
        0x2d0 + u32::from(x)
    } else {
        match x {
            0xa1 => 0x2018,
            0xa2 => 0x2019,
            0xaf => 0x2015,
            _ => return None,
        }
    };
    char::from_u32(cp)
}
