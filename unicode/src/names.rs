use super::*;
struct Names {
    code: HashMap<char, &'static str>,
    text: HashMap<&'static str, String>,
}
static RECORDS: LazyLock<String> =
    LazyLock::new(|| expand(include_bytes!(concat!(env!("OUT_DIR"), "/names.z"))));
static NAMES: LazyLock<Names> = LazyLock::new(|| {
    let mut names = Names {
        code: HashMap::new(),
        text: HashMap::new(),
    };
    for line in RECORDS.lines() {
        let (key, name) = line.split_once(';').unwrap();
        if !key.starts_with('+') {
            names.code.insert(decode(key), name);
        }
        let text = key
            .trim_start_matches('+')
            .split_whitespace()
            .map(decode)
            .collect();
        names.text.insert(name, text);
    }
    names
});
const L: [&str; 19] = [
    "G", "GG", "N", "D", "DD", "R", "M", "B", "BB", "S", "SS", "", "J", "JJ", "C", "K", "T", "P",
    "H",
];
const V: [&str; 21] = [
    "A", "AE", "YA", "YAE", "EO", "E", "YEO", "YE", "O", "WA", "WAE", "OE", "YO", "U", "WEO", "WE",
    "WI", "YU", "EU", "YI", "I",
];
const T: [&str; 28] = [
    "", "G", "GG", "GS", "N", "NJ", "NH", "D", "L", "LG", "LM", "LB", "LS", "LT", "LP", "LH", "M",
    "B", "BS", "S", "SS", "NG", "J", "C", "K", "T", "P", "H",
];
pub fn name(c: char) -> Option<Cow<'static, str>> {
    let n = c as usize;
    let value = match properties(c).algorithm {
        1 => format!("CJK UNIFIED IDEOGRAPH-{n:X}"),
        2 => {
            let s = n - 0xac00;
            format!(
                "HANGUL SYLLABLE {}{}{}",
                L[s / 588],
                V[s / 28 % 21],
                T[s % 28]
            )
        }
        3 => format!("TANGUT IDEOGRAPH-{n:X}"),
        _ => return NAMES.code.get(&c).copied().map(Cow::Borrowed),
    };
    Some(Cow::Owned(value))
}
pub fn lookup(input: &str) -> Option<String> {
    let key = input.to_ascii_uppercase();
    if let Some(h) = key.strip_prefix("HANGUL SYLLABLE ") {
        for (i, l) in L.iter().enumerate() {
            let Some(rest) = h.strip_prefix(l) else {
                continue;
            };
            for (j, v) in V.iter().enumerate() {
                if let Some(t) = rest.strip_prefix(v)
                    && let Some(k) = T.iter().position(|s| *s == t)
                {
                    return char::from_u32(0xac00 + (i * 588 + j * 28 + k) as u32)
                        .map(String::from);
                }
            }
        }
        return None;
    }
    for prefix in ["CJK UNIFIED IDEOGRAPH-", "TANGUT IDEOGRAPH-"] {
        if let Some(code) = key.strip_prefix(prefix) {
            let c = char::from_u32(u32::from_str_radix(code, 16).ok()?)?;
            return (name(c)?.as_ref() == key).then(|| c.to_string());
        }
    }
    NAMES.text.get(key.as_str()).cloned()
}
