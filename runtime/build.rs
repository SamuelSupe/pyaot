fn main() {
    let dir = std::path::Path::new("vendor/expat");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut build = cc::Build::new();
    build.include(dir).define("XML_STATIC", None);
    for source in ["xmlparse.c", "xmlrole.c", "xmltok.c", "xcs.c"] {
        build.file(dir.join(source));
    }
    build.compile("pyaot_expat");
}
