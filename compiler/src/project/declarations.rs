//! Validate declarations through the same source mapping and scope lowering as check.
use super::Source;
use crate::{diagnostics, lower::Unit};

#[test]
fn binding_errors_report_the_conflicting_statement() {
    for (text, line, col, message) in [
        (
            "def f():\n    global x\n    x=1\n    global x",
            4,
            5,
            "name 'x' is assigned to before global declaration",
        ),
        (
            "def f():\n    global flag\n    flag: str",
            3,
            5,
            "annotated name 'flag' can't be global",
        ),
        (
            "def f():\n    def g():\n        n: int=1\n        nonlocal n",
            4,
            9,
            "annotated name 'n' can't be nonlocal",
        ),
        (
            "class C:\n    def f(__x):\n        global _C__x",
            3,
            9,
            "name '_C__x' is parameter and global",
        ),
        (
            "def f():\n    [x for x in seq]\n    global seq",
            3,
            5,
            "name 'seq' is used prior to global declaration",
        ),
        (
            "def f():\n    nonlocal z, a",
            2,
            5,
            "no binding for nonlocal 'z' found",
        ),
        (
            "def f(*a, a): pass",
            1,
            8,
            "duplicate parameter 'a' in function definition",
        ),
        (
            "class A:\n    def f(self,_A__x, __x): pass",
            2,
            23,
            "duplicate parameter '__x' in function definition",
        ),
        (
            "class A:\n    f = lambda __x,_A__x: 0",
            2,
            20,
            "duplicate parameter '_A__x' in function definition",
        ),
    ] {
        let src = Source::parse("scope.py".into(), "__main__".into(), false, text).unwrap();
        let err = Unit::compile(&[src], false)
            .err()
            .expect("invalid binding accepted");
        let report = diagnostics::located(&format!("{err:#}"));
        assert_eq!(report["code"], "E101", "{text}");
        assert_eq!(report["line"], line, "{text}");
        assert_eq!(report["column"], col, "{text}");
        assert_eq!(report["message"], message, "{text}");
    }
}

#[test]
fn dynamic_calls_resolve_in_the_scope_that_executes_them() {
    for text in [
        "def outer(eval):\n    class A:\n        def f(self): return eval('x')",
        "global eval\neval=lambda text: 7\nprint(eval('x'))",
        "def eval(text): return 7\ndef f():\n    global eval\n    return eval('x')",
        "def f(compile):\n    class A:\n        x=[compile('x') for _ in (1,)]",
        "def f[eval]():\n    return eval('x')",
    ] {
        let src = Source::parse("scope.py".into(), "__main__".into(), false, text).unwrap();
        Unit::compile(&[src], false).unwrap_or_else(|e| panic!("{text}\n{e:#}"));
    }
    let text = "class C:
    eval = staticmethod(lambda text: 7)
    compile = lambda text: 3
    def f(self): return eval('x')
    values = [compile('x', 'p', 'eval') for _ in (1,)]
def outer(eval):
    def inner():
        global eval
        return eval('x')
    try:
        if x: return x
    finally:
        exec('pass')";
    let src = Source::parse("scope.py".into(), "__main__".into(), false, text).unwrap();
    let err = Unit::compile(&[src], false).err().expect("missing E301");
    let report = diagnostics::failed(&err);
    assert_eq!(report["dynamic_code"]["scan_complete"], true);
    // Multiple lowered exits through finally represent only one source site.
    assert_eq!(report["dynamic_code"]["calls"], 4);
    let mut sites = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            assert_eq!(d["code"], "E301");
            (d["line"].as_u64().unwrap(), d["builtin"].as_str().unwrap())
        })
        .collect::<Vec<_>>();
    sites.sort_unstable();
    assert_eq!(
        sites,
        [(4, "eval"), (5, "compile"), (9, "eval"), (13, "exec")]
    );
}

#[test]
fn later_scope_error_marks_incomplete_dynamic_scan() {
    let text = "eval('1')\ndef f():\n    nonlocal missing\nexec('pass')";
    let src = Source::parse("scope.py".into(), "__main__".into(), false, text).unwrap();
    let err = Unit::compile(&[src], false)
        .err()
        .expect("invalid program accepted");
    let report = diagnostics::failed(&err);
    assert_eq!(report["dynamic_code"]["scan_complete"], false);
    assert_eq!(report["dynamic_code"]["calls"], 1);
    assert_eq!(report["diagnostics"][0]["code"], "E301");
    assert_eq!(report["diagnostics"][1]["code"], "E101");
    assert_eq!(report["diagnostics"][1]["line"], 3);
}
