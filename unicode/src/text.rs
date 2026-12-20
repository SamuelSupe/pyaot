//! Native backing for Python strings, which can also contain lone surrogates.
//!
//! No invalid Rust str is ever formed. Surrogates occupy 2048 private scalars.
//! Real characters in that interval and the two escape alphabets are encoded
//! with disjoint lead and trail scalars. Thus no code point is a substring of
//! another, and concatenation preserves all boundaries (including two adjacent
//! surrogate code points). Normal UTF-8 does not change outside this interval.
const BASE: u32 = 0xf0000;
const LEAD: u32 = BASE + 0x800;
const TRAIL: u32 = LEAD + 64;
const END: u32 = TRAIL + 64;

pub fn reserved(cp: u32) -> bool {
    (BASE..END).contains(&cp)
}
pub fn surrogate(cp: u32) -> bool {
    (0xd800..=0xdfff).contains(&cp)
}
pub fn special(s: &str) -> bool {
    s.as_bytes().contains(&0xf3) && s.chars().any(|c| reserved(c as u32))
}
pub fn wide(s: &str) -> bool {
    s.as_bytes().contains(&0xf3) && s.chars().any(|c| (LEAD..TRAIL).contains(&(c as u32)))
}
pub fn push(out: &mut String, cp: u32) {
    if surrogate(cp) {
        out.push(char::from_u32(BASE + cp - 0xd800).unwrap())
    } else if reserved(cp) {
        out.push(char::from_u32(LEAD + ((cp - BASE) >> 6)).unwrap());
        out.push(char::from_u32(TRAIL + ((cp - BASE) & 63)).unwrap());
    } else {
        out.push(char::from_u32(cp).expect("code point out of range"))
    }
}
pub fn one(cp: u32) -> String {
    let mut s = String::new();
    push(&mut s, cp);
    s
}

pub fn from_points(it: impl IntoIterator<Item = u32>) -> String {
    let mut out = String::new();
    for cp in it {
        push(&mut out, cp)
    }
    out
}
pub fn append_str(out: &mut String, s: &str) {
    if special(s) {
        for ch in s.chars() {
            push(out, ch as u32)
        }
    } else {
        out.push_str(s)
    }
}
pub fn from_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    append_str(&mut out, s);
    out
}
pub fn units(mut s: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        let mut chars = s.chars();
        let c = chars.next()? as u32;
        let mut size = s.len() - chars.as_str().len();
        if (LEAD..TRAIL).contains(&c)
            && chars
                .next()
                .is_some_and(|t| (TRAIL..END).contains(&(t as u32)))
        {
            size = s.len() - chars.as_str().len();
        }
        let (unit, tail) = s.split_at(size);
        s = tail;
        Some(unit)
    })
}
pub fn point(unit: &str) -> u32 {
    let mut chars = unit.chars();
    let c = chars.next().expect("empty Python text unit") as u32;
    if (BASE..LEAD).contains(&c) {
        return c - BASE + 0xd800;
    }
    if (LEAD..TRAIL).contains(&c)
        && let Some(t) = chars.next()
        && (TRAIL..END).contains(&(t as u32))
    {
        let n = BASE + ((c - LEAD) << 6) + (t as u32 - TRAIL);
        if n < END {
            return n;
        }
    }
    c
}
pub fn points(s: &str) -> impl Iterator<Item = u32> + '_ {
    units(s).map(point)
}
pub fn len(s: &str) -> usize {
    if s.is_ascii() {
        s.len()
    } else if wide(s) {
        units(s).count()
    } else {
        s.chars().count()
    }
}
pub fn single(s: &str) -> Option<u32> {
    let mut it = points(s);
    let point = it.next()?;
    it.next().is_none().then_some(point)
}
pub fn escaped(cp: u32) -> String {
    if cp <= 255 {
        format!("\\x{cp:02x}")
    } else if cp <= 65535 {
        format!("\\u{cp:04x}")
    } else {
        format!("\\U{cp:08x}")
    }
}

/// Python literal spelling, shared by repr() and postponed annotations.
pub fn quote(text: &str, ascii: bool, bytes: bool) -> String {
    let c = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut s = if bytes { "b".to_owned() } else { String::new() };
    s.push(c);
    for unit in units(text) {
        let cp = point(unit);
        let Some(ch) = char::from_u32(cp) else {
            s.push_str(&escaped(cp));
            continue;
        };
        match ch {
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            '\\' => s.push_str("\\\\"),
            x if x == c => {
                s.push('\\');
                s.push(x)
            }
            x if !crate::printable(x) || (ascii || bytes) && !x.is_ascii() => {
                s.push_str(&escaped(x as u32))
            }
            _ => s.push_str(unit),
        }
    }
    s.push(c);
    s
}

pub fn expand_tabs(s: &str, width: usize) -> String {
    if !s.contains('\t') {
        return s.to_owned();
    }
    let mut output = String::with_capacity(s.len());
    let mut column = 0;
    for unit in units(s) {
        match unit {
            "\t" if width > 0 => {
                let spaces = width - column % width;
                output.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            }
            "\t" => {}
            "\r" | "\n" => {
                output.push_str(unit);
                column = 0
            }
            _ => {
                output.push_str(unit);
                column += 1
            }
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_code_points_are_distinct_and_reversible() {
        let mut text = String::new();
        for cp in 0..=0x10ffff {
            push(&mut text, cp)
        }
        assert_eq!(len(&text), 0x110000);
        assert!(points(&text).eq(0..=0x10ffff));
        assert_ne!(one(0xd800), one(BASE));
        assert!(!one(LEAD).contains(&one(0xd800)));
        assert_eq!(from_str("hello 中文 😀"), "hello 中文 😀");
    }
}
