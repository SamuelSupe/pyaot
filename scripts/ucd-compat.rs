//! Extract the Unicode 3.2 differences from the pinned CPython source tarball.
//! Build with rustc. No interpreter or C compilation is involved.
use std::{env, fmt::Write, fs, path::Path};
fn block<'a>(source: &'a str, name: &str) -> &'a str {
    let (_, tail) = source.split_once(&format!("{name}[] = {{")).expect("expected table");
    tail.split_once("};").unwrap().0
}
fn main(){
    let source = fs::read_to_string(env::args().nth(1).expect("Modules/unicodedata_db.h")).unwrap();
    let dest = Path::new("unicode/src/compat");
    fs::create_dir_all(dest).unwrap();
    let mut out=String::from("// Derived from CPython 3.15.3 Modules/unicodedata_db.h by scripts/ucd-compat.rs.\n");
    for (kind,name) in [("CATEGORY","Category"),("BIDI","Bidirectional"),("WIDTH","EastAsianWidth")]{
        let data=block(&source,&format!("_PyUnicode_{name}Names"));
        let names=data.split('"').skip(1).step_by(2).collect::<Vec<_>>();
        writeln!(out,"const {kind}: &[&str] = &{names:?};").unwrap();
    }
    out.push_str("const RECORDS: &[Change] = &[\n");
    let mut count=0;
    for line in block(&source,"change_records_3_2_0").lines().filter(|s|s.contains('{')){
        let row=line.split_once('{').unwrap().1.split_once('}').unwrap().0;
        let v=row.split(',').map(str::trim).collect::<Vec<_>>();
        let [bidi,cat,decimal,mirrored,width,numeric]=v[..] else{panic!("invalid row")};
        writeln!(out,"    Change({bidi}, {cat}, {decimal}, {mirrored}, {width}, {:?}),",numeric.parse::<f64>().unwrap()).unwrap();
        count+=1;
    }
    out.push_str("];\n");
    let bytes=|name:&str|{
        block(&source,name).split(',').map(str::trim).filter(|s|!s.is_empty())
            .map(|s|s.parse::<u8>().unwrap()).collect::<Vec<_>>()
    };
    let index=bytes("changes_3_2_0_index");
    let data=bytes("changes_3_2_0_data");
    assert_eq!(index.len(),0x1100);
    assert!(index.iter().all(|i| (*i as usize+1) * 256 <= data.len()));
    assert!(data.iter().all(|i| usize::from(*i)<count));
    fs::write(dest.join("index.bin"), index).unwrap();
    fs::write(dest.join("data.bin"), data).unwrap();
    fs::write(dest.join("records.rs"), out).unwrap();
}
