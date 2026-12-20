//! Unicode 17 properties for the compiler's native support library.
use std::io::Read;
use std::{borrow::Cow, collections::HashMap, sync::LazyLock};
pub mod compat;
pub mod indentation;
pub mod legacy;
pub mod literals;
mod names;
mod normalize;
mod segmentation;
pub mod text;
pub use names::{lookup, name};
pub use normalize::{decomposition, normalize, normalize_32};
pub use segmentation::Graphemes;

pub const VERSION: &str = "17.0.0";
pub struct Row {
    category: u8,
    bidi: u8,
    width: u8,
    combining: u8,
    digit: u8,
    decimal: u8,
    gcb: u8,
    incb: u8,
    flags: u16,
    block: u16,
    number: u16,
    algorithm: u8,
}
include!(concat!(env!("OUT_DIR"), "/tables.rs"));

#[inline]
pub fn properties(c: char) -> &'static Row {
    properties_of(c as u32)
}
pub fn properties_of(cp: u32) -> &'static Row {
    let n = cp as usize;
    &ROWS[DATA[PAGES[n >> 8] as usize * 256 + (n & 255)] as usize]
}

impl Row {
    pub fn category(&self) -> &'static str {
        CATEGORY[self.category as usize]
    }
    pub fn bidi(&self) -> &'static str {
        BIDI[self.bidi as usize]
    }
    pub fn width(&self) -> &'static str {
        WIDTH[self.width as usize]
    }
    pub fn combining(&self) -> u8 {
        self.combining
    }
    pub fn digit(&self) -> Option<u8> {
        self.digit.checked_sub(1)
    }
    pub fn decimal(&self) -> Option<u8> {
        self.decimal.checked_sub(1)
    }
    pub fn numeric(&self) -> Option<f64> {
        (self.number != 0).then(|| NUMBERS[self.number as usize])
    }
    pub fn gcb(&self) -> &'static str {
        GCB[self.gcb as usize]
    }
    pub fn incb(&self) -> &'static str {
        INCB[self.incb as usize]
    }
    pub fn block(&self) -> &'static str {
        BLOCKS[self.block as usize]
    }
    pub fn mirrored(&self) -> bool {
        self.flags & 1 != 0
    }
    pub fn pictographic(&self) -> bool {
        self.flags & 2 != 0
    }
    pub fn xid_start(&self) -> bool {
        self.flags & 4 != 0
    }
    pub fn xid_continue(&self) -> bool {
        self.flags & 8 != 0
    }
    pub fn lowercase(&self) -> bool {
        self.flags & 16 != 0
    }
    pub fn uppercase(&self) -> bool {
        self.flags & 32 != 0
    }
    pub fn cased(&self) -> bool {
        self.flags & 64 != 0
    }
    pub fn case_ignorable(&self) -> bool {
        self.flags & 128 != 0
    }
    pub fn alpha(&self) -> bool {
        self.category().starts_with('L')
    }
    pub fn space(&self) -> bool {
        self.category() == "Zs" || matches!(self.bidi(), "WS" | "B" | "S")
    }
}

pub fn printable(c: char) -> bool {
    c == ' ' || !properties(c).category().starts_with(['C', 'Z'])
}
pub fn identifier(s: &str) -> bool {
    let mut it = s.chars();
    it.next()
        .is_some_and(|c| c == '_' || properties(c).xid_start())
        && it.all(|c| properties(c).xid_continue())
}
pub fn decimal_ascii(s: &str) -> Cow<'_, str> {
    if s.is_ascii() {
        return Cow::Borrowed(s);
    }
    Cow::Owned(
        s.chars()
            .map(|c| {
                properties(c)
                    .decimal()
                    .map_or(c, |digit| (digit + b'0') as char)
            })
            .collect(),
    )
}
fn expand(data: &[u8]) -> String {
    let mut text = String::new();
    flate2::read::ZlibDecoder::new(data)
        .read_to_string(&mut text)
        .expect("embedded Unicode index");
    text
}
fn decode(s: &str) -> char {
    char::from_u32(u32::from_str_radix(s, 16).unwrap()).unwrap()
}
fn case(out: &mut String, c: char, table: &[(char, &str)]) {
    match table.binary_search_by_key(&c, |x| x.0) {
        Ok(i) => out.push_str(table[i].1),
        Err(_) => out.push(c),
    }
}
pub fn change_case(s: &str, operation: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cased = false;
    let mut preceding = false;
    for (i, c) in s.char_indices() {
        let row = properties(c);
        let table = match operation {
            "upper" => UPPER,
            "casefold" => FOLD,
            "capitalize" if i == 0 => TITLE,
            "title" if !cased => TITLE,
            "swapcase" if row.lowercase() => UPPER,
            "swapcase" if !row.uppercase() => &[],
            _ => LOWER,
        };
        if c == 'Σ'
            && std::ptr::eq(table, LOWER)
            && preceding
            && !s[i + c.len_utf8()..]
                .chars()
                .map(properties)
                .find(|r| !r.case_ignorable())
                .is_some_and(Row::cased)
        {
            out.push('ς');
        } else {
            case(&mut out, c, table);
        }
        cased = row.cased();
        if !row.case_ignorable() {
            preceding = cased;
        }
    }
    out
}
