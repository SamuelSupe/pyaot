//! Import published character maps from a pristine CPython release.
//! The input is data only. This maintenance utility neither builds nor runs Python.
//! rustc --edition=2024 scripts/codec-tables.rs -o /tmp/codecs && /tmp/codecs SOURCE
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

fn unquote(s: &str) -> u16 {
    let s = &s[1..s.len() - 1];
    match s {
        "\\r" => 13,
        "\\n" => 10,
        "\\t" => 9,
        "\\\\" => 92,
        "\\'" => 39,
        "\\\"" => 34,
        _ if s.starts_with("\\x") || s.starts_with("\\u") => {
            u16::from_str_radix(&s[2..], 16).unwrap()
        }
        _ => {
            assert_eq!(s.chars().count(), 1, "unsupported entry {s:?}");
            s.chars().next().unwrap() as u16
        }
    }
}
fn norm(s: &str) -> String {
    s.replace([' ', '_', '-'], "")
}
fn single(root: &Path, bin: &mut Vec<u8>, code: &mut String) {
    let mut files: Vec<_> = fs::read_dir(root)
        .unwrap()
        .map(|x| x.unwrap().path())
        .collect();
    files.sort();
    let mut names = BTreeMap::new();
    let mut keys = BTreeMap::new();
    code.push_str("pub fn single(codec:&str)->Option<&'static [u8]>{let offset=match codec{\n");
    for path in files {
        if path.extension().is_none_or(|e| e != "py") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        let Some((head, raw)) = source.split_once("decoding_table = (") else {
            continue;
        };
        let module = path.file_stem().unwrap().to_str().unwrap();
        if module == "iso8859_1" {
            continue;
        }
        let name = head
            .split_once("name=")
            .unwrap()
            .1
            .split(['\'', '"'])
            .nth(1)
            .unwrap();
        let values: Vec<_> = raw
            .trim()
            .lines()
            .take_while(|l| !l.trim_start().starts_with(')'))
            .filter_map(|s| {
                let s = s.trim();
                if !s.starts_with(['\'', '"']) {
                    return None;
                }
                let last = s.rfind(s.chars().next().unwrap()).unwrap();
                let comment = s.find("  #").unwrap_or(s.len());
                let last = if last >= comment {
                    s[..comment].trim_end().len() - 1
                } else {
                    last
                };
                Some(unquote(&s[..=last]))
            })
            .collect();
        assert_eq!(values.len(), 256, "{module}");
        writeln!(code, "{name:?}=>{},", bin.len()).unwrap();
        for n in values {
            bin.extend(n.to_le_bytes())
        }
        names.insert(module.to_string(), name.to_string());
    }
    code.push_str("_=>return None};Some(&DATA[offset..offset+512])}\n");
    for c in [
        "gbk",
        "gb18030",
        "gb2312",
        "big5",
        "cp950",
        "shift_jis",
        "cp932",
        "euc_jp",
        "euc_kr",
        "cp949", "big5hkscs", "johab", "shift_jisx0213", "shift_jis_2004",
        "euc_jisx0213", "euc_jis_2004", "hz", "iso2022_jp", "iso2022_jp_1", "iso2022_jp_2",
        "iso2022_jp_3", "iso2022_jp_2004", "iso2022_jp_ext", "iso2022_kr",
    ] {
        names.insert(c.into(), c.into());
    }
    for (a, b) in &names {
        keys.insert(norm(a), b.clone());
        keys.insert(norm(b), b.clone());
    }
    for line in fs::read_to_string(root.join("aliases.py")).unwrap().lines() {
        if !line.trim_start().starts_with('\'') {
            continue;
        }
        let mut parts = line.split('\'');
        let alias = parts.nth(1).unwrap();
        if let Some(target) = parts.nth(1).and_then(|k| names.get(k)) {
            keys.insert(norm(alias), target.clone());
        }
    }
    code.push_str("pub fn legacy(alias:&str)->Option<&'static str>{Some(match alias{\n");
    for (alias, name) in keys {
        writeln!(code, "{alias:?}=>{name:?},").unwrap();
    }
    code.push_str("_=>return None})}\n");
}
fn contents<'a>(s: &'a str, start: &str) -> &'a str {
    s.split_once(start)
        .unwrap_or_else(|| panic!("missing {start}"))
        .1
        .split_once("={")
        .unwrap()
        .1
        .split_once("};")
        .unwrap()
        .0
}
fn cjk(root: &Path, bin: &mut Vec<u8>, code: &mut String) {
    for (region, keys) in [
        (
            "cn",
            "gb2312_dec gbkext_dec gbcommon_enc gb18030ext_dec gb18030ext_enc",
        ),
        ("tw", "big5_dec big5_enc cp950ext_dec cp950ext_enc"),
        ("hk", "big5hkscs_dec big5hkscs_bmp_enc big5hkscs_nonbmp_enc"),
        (
            "jp",
            "jisx0208_dec jisx0212_dec jisxcommon_enc cp932ext_dec cp932ext_enc jisx0213_1_bmp_dec jisx0213_2_bmp_dec jisx0213_bmp_enc jisx0213_1_emp_dec jisx0213_2_emp_dec jisx0213_emp_enc",
        ),
        ("kr", "ksx1001_dec cp949ext_dec cp949_enc"),
    ] {
        let source = fs::read_to_string(root.join(format!("mappings_{region}.h")))
            .unwrap()
            .replace(char::is_whitespace, "");
        for table in keys.split_whitespace() {
            let values: Vec<u16> = contents(&source, &format!("__{table}map["))
                .split(',')
                .filter(|v| !v.is_empty())
                .map(|s| match s {
                    "U" | "N" => u16::MAX,
                    "M" => 0xfffe, // the next scalar may complete a pair
                    _ => s
                        .parse()
                        .unwrap_or_else(|_| panic!("bad value {s} in {table}")),
                })
                .collect();
            writeln!(
                code,
                "pub const {}:usize={};",
                table.to_ascii_uppercase(),
                bin.len()
            )
            .unwrap();
            let index = contents(&source, &format!("index{table}map[256]"));
            let mut count = 0;
            for row in index.split('{').skip(1) {
                let p: Vec<_> = row.split('}').next().unwrap().split(',').collect();
                if let Some((_, offset)) = p[0].split_once('+') {
                    let base = offset.parse::<u16>().unwrap();
                    let lo = p[1].parse::<u8>().unwrap();
                    let hi = p[2].parse::<u8>().unwrap();
                    assert!(base as usize + ((hi - lo) as usize) < values.len());
                    bin.extend(base.to_le_bytes());
                    bin.extend([lo, hi]);
                } else {
                    bin.extend([0, 0, 1, 0])
                }
                count += 1;
            }
            assert_eq!(count, 256);
            for n in values {
                bin.extend(n.to_le_bytes())
            }
        }
        if region == "hk" {
            for (suffix,start) in [(0,0x8740),(12130,0xc6a1),(21924,0xf9d6)] {
                let bits = contents(&source,&format!("big5hkscs_phint_{suffix}[]"));
                writeln!(code,"pub const HINT_{start:X}:&[u8]=&[{bits}];").unwrap();
            }
        }
        if region == "jp" {
            let pairs = fs::read_to_string(root.join("mappings_jisx0213_pair.h")).unwrap().replace(char::is_whitespace,"");
            let data=contents(&pairs,"jisx0213_pair_encmap[JISX0213_ENCPAIRS]");
            code.push_str("pub const JIS_PAIRS:&[(u32,u16)]=&[\n");
            for row in data.split('{').skip(1){
                let pair=row.split('}').next().unwrap();
                writeln!(code,"({pair}),").unwrap();
            }
            code.push_str("];\n");
        }
        if region=="kr" {
            let kr = fs::read_to_string(root.join("_codecs_kr.c")).unwrap().replace(char::is_whitespace,"");
            for (name,kind) in [("u2johabjamo","u16"),("u2johabidx_choseong","u16"),("u2johabidx_jungseong","u16"),("u2johabidx_jongseong","u16")]{
                let nums=contents(&kr,&format!("{name}["));
                writeln!(code,"pub const {}:&[{kind}]=&[{nums}];",name.to_uppercase()).unwrap();
            }
        }
        if region == "cn" {
            code.push_str("pub const GB18030:&[(u32,u32,u32)]=&[\n");
            let rows = contents(&source, "gb18030_to_unibmp_ranges[]");
            for row in rows.split('{').skip(1) {
                let triple = row.split('}').next().unwrap();
                if !triple.starts_with("0,0,") {
                    writeln!(code, "({triple}),").unwrap()
                }
            }
            code.push_str("];\n");
        }
    }
}
fn main() {
    let arg = std::env::args().nth(1).unwrap();
    let base = Path::new(&arg);
    let mut data = Vec::new();
    let mut code = String::from(
        "// Character maps derived from CPython 3.15.3 under PSF-2.0. See scripts/codec-tables.rs.\npub(super) static DATA:&[u8]=include_bytes!(\"tables.bin\");\n",
    );
    single(&base.join("Lib/encodings"), &mut data, &mut code);
    cjk(&base.join("Modules/cjkcodecs"), &mut data, &mut code);
    fs::write("unicode/src/legacy/tables.bin", data).unwrap();
    fs::write("unicode/src/legacy/tables.rs", code).unwrap();
}
