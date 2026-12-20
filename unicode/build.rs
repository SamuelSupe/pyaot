//! Assemble a two-level property trie from the offline Unicode data. The
//! two text indexes are compressed separately and decoded only on first use.
use flate2::{Compression, read::GzDecoder, write::ZlibEncoder};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::path::PathBuf;

#[derive(Default, Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Debug)]
struct Row {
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
fn data(name: &str) -> String {
    let path = format!("data/{name}.txt.gz");
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text
}
fn lines(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .map(|l| l.split('#').next().unwrap().trim())
        .filter(|l| !l.is_empty())
        .map(|l| l.split(';').map(str::trim).collect())
}
fn number(s: &str) -> usize {
    usize::from_str_radix(s, 16).unwrap()
}
fn ch(s: &str) -> char {
    char::from_u32(number(s) as u32).unwrap()
}
fn seq(s: &str) -> String {
    s.split_whitespace().map(ch).collect()
}
fn span(s: &str) -> std::ops::RangeInclusive<usize> {
    let (a, b) = s.split_once("..").unwrap_or((s, s));
    number(a)..=number(b)
}
fn index(table: &mut Vec<String>, s: &str) -> u16 {
    if let Some(i) = table.iter().position(|v| v == s) {
        return i.try_into().unwrap();
    }
    let i = table.len();
    table.push(s.to_string());
    i.try_into().unwrap()
}
fn byte(table: &mut Vec<String>, s: &str) -> u8 {
    index(table, s).try_into().unwrap()
}
fn compressed(data: String) -> Vec<u8> {
    let mut stream = ZlibEncoder::new(Vec::new(), Compression::best());
    stream.write_all(data.as_bytes()).unwrap();
    stream.finish().unwrap()
}
fn emit_map(code: &mut String, name: &str, map: BTreeMap<char, String>) {
    writeln!(code, "static {name}: &[(char,&str)] = &[").unwrap();
    for (from, to) in map {
        if to != from.to_string() {
            writeln!(code, "({from:?},{to:?}),").unwrap();
        }
    }
    code.push_str("];\n");
}
fn main() {
    println!("cargo:rerun-if-changed=data");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let mut rows = vec![Row::default(); 0x110000];
    let mut category = vec!["Cn".to_string()];
    let mut bidi = vec![String::new()];
    let mut width = vec!["N".to_string()];
    let mut blocks = vec!["No_Block".to_string()];
    let mut gcb = vec!["Other".to_string()];
    let mut incb = vec!["None".to_string()];
    let mut numbers = vec![0.0f64];
    let mut names = String::new();
    let mut decompositions = String::new();
    let mut exclude = BTreeSet::new();
    for fields in lines(&data("DerivedNormalizationProps")) {
        if fields[1] == "Full_Composition_Exclusion" {
            exclude.extend(span(fields[0]));
        }
    }
    let mut first = 0;
    let (mut upper, mut lower, mut title, mut fold) = (
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
        BTreeMap::new(),
    );
    for f in lines(&data("UnicodeData")) {
        let n = number(f[0]);
        let name = f[1];
        if name.ends_with(", First>") {
            first = n;
            continue;
        }
        let start = if name.ends_with(", Last>") { first } else { n };
        let mut row = Row {
            category: byte(&mut category, f[2]),
            bidi: byte(&mut bidi, f[4]),
            combining: f[3].parse().unwrap(),
            digit: f[7].parse::<u8>().map_or(0, |i| i + 1),
            decimal: f[6].parse::<u8>().map_or(0, |i| i + 1),
            flags: u16::from(f[9] == "Y"),
            ..Default::default()
        };
        if !name.starts_with('<') {
            writeln!(names, "{};{name}", f[0]).unwrap();
        } else if name.starts_with("<CJK Ideograph") {
            row.algorithm = 1;
        } else if name.starts_with("<Hangul Syllable") {
            row.algorithm = 2;
        } else if name.starts_with("<Tangut Ideograph") {
            row.algorithm = 3;
        }
        rows[start..=n].fill(row);
        if !f[5].is_empty() {
            writeln!(
                decompositions,
                "{};{};{}",
                f[0],
                f[5],
                u8::from(!exclude.contains(&n))
            )
            .unwrap();
        }
        for (to, table) in [
            (f[12], &mut upper),
            (f[13], &mut lower),
            (f[14], &mut title),
        ] {
            if !to.is_empty() {
                table.insert(ch(f[0]), seq(to));
            }
        }
    }
    for f in lines(&data("SpecialCasing")) {
        if f[4].is_empty() {
            let c = ch(f[0]);
            lower.insert(c, seq(f[1]));
            title.insert(c, seq(f[2]));
            upper.insert(c, seq(f[3]));
        }
    }
    for f in lines(&data("CaseFolding")) {
        if matches!(f[1], "F" | "C") {
            fold.insert(ch(f[0]), seq(f[2]));
        }
    }
    for f in lines(&data("NameAliases")) {
        writeln!(names, "+{};{}", f[0], f[1]).unwrap();
    }
    for f in lines(&data("NamedSequences")) {
        writeln!(names, "+{};{}", f[1], f[0]).unwrap();
    }
    for f in lines(&data("DerivedNumericValues")) {
        let numeric = if let Some((a, b)) = f[3].split_once('/') {
            a.parse::<f64>().unwrap() / b.parse::<f64>().unwrap()
        } else {
            f[3].parse().unwrap()
        };
        let id = numbers
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, v)| **v == numeric)
            .map(|p| p.0)
            .unwrap_or_else(|| {
                numbers.push(numeric);
                numbers.len() - 1
            });
        for n in span(f[0]) {
            rows[n].number = id.try_into().unwrap();
        }
    }
    // Unassigned code points also have bidi classes. Overrides for RTL
    // blocks precede the explicit ranges (including noncharacters).
    let derived = data("DerivedBidiClass");
    for line in derived
        .lines()
        .filter_map(|s| s.strip_prefix("# @missing: "))
    {
        let (ranges, name) = line.split_once(';').unwrap();
        let short = match name.trim() {
            "Left_To_Right" => "L",
            "Right_To_Left" => "R",
            "Arabic_Letter" => "AL",
            "European_Terminator" => "ET",
            _ => panic!("unrecognized default bidi class"),
        };
        let id = byte(&mut bidi, short);
        for n in span(ranges.trim()) {
            rows[n].bidi = id;
        }
    }
    for f in lines(&derived) {
        let id = byte(&mut bidi, f[1]);
        for n in span(f[0]) {
            rows[n].bidi = id;
        }
    }
    for f in lines(&data("EastAsianWidth")) {
        let id = byte(&mut width, f[1]);
        for n in span(f[0]) {
            rows[n].width = id;
        }
    }
    for f in lines(&data("Blocks")) {
        let id = index(&mut blocks, f[1]);
        for n in span(f[0]) {
            rows[n].block = id;
        }
    }
    for f in lines(&data("GraphemeBreakProperty")) {
        let id = byte(&mut gcb, f[1]);
        for n in span(f[0]) {
            rows[n].gcb = id;
        }
    }
    for f in lines(&data("emoji-data")) {
        if f[1] == "Extended_Pictographic" {
            for n in span(f[0]) {
                rows[n].flags |= 2;
            }
        }
    }
    for f in lines(&data("DerivedCoreProperties")) {
        if f[1] == "InCB" {
            let id = byte(&mut incb, f[2]);
            for n in span(f[0]) {
                rows[n].incb = id;
            }
            continue;
        }
        let flag = match f[1] {
            "XID_Start" => 4,
            "XID_Continue" => 8,
            "Lowercase" => 16,
            "Uppercase" => 32,
            "Cased" => 64,
            "Case_Ignorable" => 128,
            _ => continue,
        };
        for n in span(f[0]) {
            rows[n].flags |= flag;
        }
    }
    let mut code = String::new();
    for (name, t) in [
        ("CATEGORY", category),
        ("BIDI", bidi),
        ("WIDTH", width),
        ("GCB", gcb),
        ("INCB", incb),
        ("BLOCKS", blocks),
    ] {
        writeln!(code, "static {name}: &[&str] = &{t:?};").unwrap();
    }
    writeln!(code, "static NUMBERS: &[f64] = &{numbers:?};").unwrap();
    emit_map(&mut code, "TITLE", title);
    emit_map(&mut code, "LOWER", lower);
    emit_map(&mut code, "UPPER", upper);
    emit_map(&mut code, "FOLD", fold);
    writeln!(code, "static ROWS: &[Row] = &[").unwrap();
    let mut unique = BTreeMap::new();
    let mut pages = BTreeMap::new();
    let mut page_index = Vec::new();
    let mut page_data = Vec::new();
    let (blocks, tail) = rows.as_chunks::<256>();
    assert!(tail.is_empty(), "Unicode range must end at a page boundary");
    for page in blocks {
        let mut ids = Vec::with_capacity(256);
        for &row in page {
            let next = u16::try_from(unique.len()).unwrap();
            let id = unique.entry(row).or_insert_with(|| {
                writeln!(code, "{row:?},").unwrap();
                next
            });
            ids.push(*id);
        }
        let next = u16::try_from(pages.len()).unwrap();
        let id = pages.entry(ids.clone()).or_insert_with(|| {
            page_data.extend(ids);
            next
        });
        page_index.push(*id);
    }
    code.push_str("];\n");
    writeln!(
        code,
        "static PAGES: &[u16] = &{page_index:?};\nstatic DATA: &[u16] = &{page_data:?};"
    )
    .unwrap();
    std::fs::write(out.join("tables.rs"), code).unwrap();
    std::fs::write(out.join("names.z"), compressed(names)).unwrap();
    std::fs::write(out.join("decomposition.z"), compressed(decompositions)).unwrap();
}
