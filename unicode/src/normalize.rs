//! Canonical ordering and composition per Unicode Standard Annex #15.
//! Modern Hangul is handled algorithmically, including isolated Jamo.
use super::*;

struct Mapping {
    raw: &'static str,
    compat: bool,
    parts: Vec<char>,
}
struct Normalization {
    decompositions: HashMap<char, Mapping>,
    compositions: HashMap<(char, char), char>,
}
static RECORDS: LazyLock<String> =
    LazyLock::new(|| expand(include_bytes!(concat!(env!("OUT_DIR"), "/decomposition.z"))));
static TABLES: LazyLock<Normalization> = LazyLock::new(|| {
    let mut n = Normalization {
        decompositions: HashMap::new(),
        compositions: HashMap::new(),
    };
    for line in RECORDS.lines() {
        let mut f = line.split(';');
        let c = decode(f.next().unwrap());
        let raw = f.next().unwrap();
        let compat = raw.starts_with('<');
        let parts = raw
            .split_whitespace()
            .skip(usize::from(compat))
            .map(decode)
            .collect::<Vec<_>>();
        if !compat
            && f.next() == Some("1")
            && let [a, b] = parts.as_slice()
        {
            n.compositions.insert((*a, *b), c);
        }
        n.decompositions.insert(c, Mapping { raw, compat, parts });
    }
    n
});

pub fn decomposition(c: char) -> Cow<'static, str> {
    let v = c as u32;
    if (0xac00..0xd7a4).contains(&v) {
        let n = v - 0xac00;
        let mut result = format!("{:04X} {:04X}", 0x1100 + n / 588, 0x1161 + n % 588 / 28);
        if !n.is_multiple_of(28) {
            result.push_str(&format!(" {:04X}", 0x11a7 + n % 28));
        }
        return Cow::Owned(result);
    }
    Cow::Borrowed(TABLES.decompositions.get(&c).map_or("", |m| m.raw))
}

fn decompose(c: char, compat: bool, out: &mut Vec<char>) {
    let v = c as u32;
    if (0xac00..0xd7a4).contains(&v) {
        let n = v - 0xac00;
        out.push(char::from_u32(0x1100 + n / 588).unwrap());
        out.push(char::from_u32(0x1161 + n % 588 / 28).unwrap());
        if !n.is_multiple_of(28) {
            out.push(char::from_u32(0x11a7 + n % 28).unwrap());
        }
    } else if let Some(map) = TABLES.decompositions.get(&c)
        && (compat || !map.compat)
    {
        for &part in &map.parts {
            decompose(part, compat, out)
        }
    } else {
        out.push(c)
    }
}
fn compose(base: char, ch: char) -> Option<char> {
    let a = base as u32;
    let b = ch as u32;
    if (0x1100..0x1113).contains(&a) && (0x1161..0x1176).contains(&b) {
        char::from_u32(0xac00 + (a - 0x1100) * 588 + (b - 0x1161) * 28)
    } else if (0xac00..0xd7a4).contains(&a)
        && (a - 0xac00).is_multiple_of(28)
        && (0x11a8..0x11c3).contains(&b)
    {
        char::from_u32(a + (b - 0x11a7))
    } else {
        TABLES.compositions.get(&(base, ch)).copied()
    }
}

pub fn normalize(form: &str, text: &str) -> Option<String> {
    normalize_version(form, text, false)
}
pub fn normalize_32(form: &str, text: &str) -> Option<String> {
    normalize_version(form, text, true)
}
fn normalize_version(form: &str, text: &str, old: bool) -> Option<String> {
    let compat = match form {
        "NFKC" | "NFKD" => true,
        "NFC" | "NFD" => false,
        _ => return None,
    };
    if text.is_ascii() {
        return Some(text.to_string());
    }
    let mut chars = Vec::with_capacity(text.len());
    for c in text.chars() {
        if old && crate::compat::change(c as u32).unassigned() {
            chars.push(c)
        } else {
            decompose(
                if old { crate::compat::correction(c) } else { c },
                compat,
                &mut chars,
            )
        }
    }
    // Sort individual non-starter runs stably. Very long reversed runs must
    // not trigger a quadratic insertion loop.
    let mut start = 0;
    for i in 0..=chars.len() {
        if i == chars.len() || properties(chars[i]).combining == 0 {
            if i > start + 1 {
                chars[start..i].sort_by_key(|c| properties(*c).combining);
            }
            start = i + 1;
        }
    }
    if form.ends_with('D') {
        return Some(chars.into_iter().collect());
    }
    let mut out = Vec::with_capacity(chars.len());
    let mut starter = None;
    let mut previous = 0;
    for c in chars {
        let cc = properties(c).combining;
        if (previous == 0 || previous < cc)
            && let Some(i) = starter
            && let Some(pair) = compose(out[i], c)
        {
            out[i] = pair;
            continue;
        }
        if cc == 0 {
            starter = Some(out.len());
        }
        previous = cc;
        out.push(c);
    }
    Some(out.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_normalization_conformance() {
        let mut text = String::new();
        flate2::read::GzDecoder::new(&include_bytes!("../data/NormalizationTest.txt.gz")[..])
            .read_to_string(&mut text)
            .unwrap();
        let mut count = 0;
        for (i, line) in text.lines().enumerate() {
            let row = line.split('#').next().unwrap().trim();
            if row.is_empty() || row.starts_with('@') {
                continue;
            }
            let cols = row
                .split(';')
                .take(5)
                .map(|s| s.split_whitespace().map(decode).collect::<String>())
                .collect::<Vec<_>>();
            for (mode, expected) in [
                ("NFC", [1, 1, 1, 3, 3]),
                ("NFD", [2, 2, 2, 4, 4]),
                ("NFKC", [3; 5]),
                ("NFKD", [4; 5]),
            ] {
                for (source, slot) in cols.iter().zip(expected) {
                    assert_eq!(
                        normalize(mode, source).unwrap(),
                        cols[slot],
                        "line {}, {mode}",
                        i + 1
                    );
                }
            }
            count += 1;
        }
        assert_eq!(count, 20034);
    }
}
