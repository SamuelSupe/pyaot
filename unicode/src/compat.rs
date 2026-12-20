//! Read-only Unicode 3.2 compatibility for legacy IDNA and Stringprep.
//! An unchanged field has value 255. Category index zero is unassigned.
use crate::Row;
pub struct Change(u8, u8, u8, u8, u8, f64);
include!("compat/records.rs");

pub fn change(cp: u32) -> &'static Change {
    static INDEX: &[u8] = include_bytes!("compat/index.bin");
    static DATA: &[u8] = include_bytes!("compat/data.bin");
    if cp > 0x10ffff {
        return &RECORDS[0];
    }
    let block = INDEX[(cp >> 8) as usize] as usize;
    &RECORDS[DATA[block * 256 + (cp as usize & 255)] as usize]
}
impl Change {
    pub fn unassigned(&self) -> bool {
        self.1 == 0
    }
    pub fn category(&self, r: &Row) -> &'static str {
        CATEGORY
            .get(self.1 as usize)
            .copied()
            .unwrap_or_else(|| r.category())
    }
    pub fn bidi(&self, r: &Row) -> &'static str {
        if self.unassigned() {
            ""
        } else {
            BIDI.get(self.0 as usize)
                .copied()
                .unwrap_or_else(|| r.bidi())
        }
    }
    pub fn decimal(&self, r: &Row) -> Option<u8> {
        if self.unassigned() {
            None
        } else if self.2 == 255 {
            r.decimal()
        } else {
            Some(self.2)
        }
    }
    pub fn mirrored(&self, r: &Row) -> bool {
        !self.unassigned()
            && if self.3 == 255 {
                r.mirrored()
            } else {
                self.3 != 0
            }
    }
    pub fn width(&self, r: &Row) -> &'static str {
        if self.unassigned() {
            "N"
        } else {
            WIDTH
                .get(self.4 as usize)
                .copied()
                .unwrap_or_else(|| r.width())
        }
    }
    pub fn numeric(&self, r: &Row) -> Option<f64> {
        if self.unassigned() || self.5 == -1.0 {
            None
        } else if self.5 == 0.0 {
            r.numeric()
        } else {
            Some(self.5)
        }
    }
}

// Unicode normalization corrections introduced after 3.2.
pub(crate) fn correction(c: char) -> char {
    match c as u32 {
        0x2f868 => '\u{2136a}',
        0x2f874 => '\u{5f33}',
        0x2f91f => '\u{43ab}',
        0x2f95f => '\u{7aae}',
        0x2f9bf => '\u{4d57}',
        _ => c,
    }
}
