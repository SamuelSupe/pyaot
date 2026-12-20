//! Data shared by the native compiler and the static runtime.
//! No executable instructions or syntax trees are serialized.
use serde::{Deserialize, Serialize};
mod metadata;
pub use metadata::{IndexedProgram, MetadataRecord, TableBounds};

// These must agree even when the user selects a runtime from another build.
// The export_name attribute requires a literal, so share it as a macro.
macro_rules! define_abi {
    ($version:literal) => {
        pub const VERSION: u32 = $version;
        #[macro_export]
        macro_rules! start_symbol {
            () => {
                concat!("pyaot_start_v", stringify!($version))
            };
        }
        pub const START: &str = start_symbol!();
    };
}
define_abi!(22);
pub const ERROR: u64 = 0;
pub const NONE: u64 = 2;
pub const FALSE: u64 = 4;
pub const TRUE: u64 = 6;
pub const END: u64 = 8;
pub const UNBOUND: u64 = 10;
pub const NOT_IMPLEMENTED: u64 = 12;
pub const ELLIPSIS: u64 = 14;
pub const INT_MIN: i64 = -(1 << 62);
pub const INT_MAX: i64 = (1 << 62) - 1;

pub fn tag_int(x: i64) -> Option<u64> {
    (INT_MIN..=INT_MAX)
        .contains(&x)
        .then_some(((x as u64) << 1) | 1)
}

#[derive(Debug, Default)]
pub struct Program<F = Vec<Code>, L = Vec<Literal>, N = String> {
    pub abi: u32,
    pub functions: F,
    pub modules: Vec<Module>,
    /// Linked module executed in the __main__ namespace for a -m build.
    pub entry_module: Option<String>,
    pub names: Vec<N>,
    pub literals: L,
    pub resources: std::collections::BTreeMap<String, Vec<u8>>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Module {
    pub name: String,
    pub entry: u32,
    pub package: bool,
    pub namespace: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, Hash, PartialEq, Eq)]
pub enum Literal {
    Int(String),
    Float(u64),
    Complex(u64, u64),
    Text(String),
    Bytes(Vec<u8>),
    None,
    Ellipsis,
    Boolean(bool),
    /// Elements name earlier entries in the pool. Acyclic by construction.
    Tuple(Vec<u32>),
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Scope {
    #[default]
    Module,
    Function,
    Comprehension,
    Class,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Signature {
    pub positional: Vec<String>,
    pub pos_only: usize,
    pub keyword_only: Vec<String>,
    pub vararg: Option<String>,
    pub kwarg: Option<String>,
}
impl Signature {
    pub fn parameters(&self) -> impl Iterator<Item = &String> {
        self.positional
            .iter()
            .chain(&self.keyword_only)
            .chain(&self.vararg)
            .chain(&self.kwarg)
    }
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClassBody {
    pub static_attributes: Vec<String>,
    pub classdict_cell: bool,
    pub string_annotations: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum SourceConstant {
    Literal(u32),
    Child(u32),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Code {
    /// Source-level references. Attributes and globals cannot be inferred
    /// reliably from a flat tuple of names without Python bytecode.
    pub names: Vec<u32>,
    pub global_reads: Vec<u32>,
    pub attr_reads: Vec<u32>,
    pub local_order: Vec<u32>,
    pub constants: Vec<SourceConstant>,
    pub class_body: Option<ClassBody>,
    pub name: String,
    pub qualname: String,
    pub file: String,
    pub module: String,
    pub line: u32,
    /// Source spans in native site order. Columns are UTF-8 byte offsets,
    /// lines are one-based and the end is exclusive. No source text is kept.
    pub positions: Vec<[u32; 4]>,
    /// First source site in the lexical parent for an inlined comprehension.
    pub inline_base: Option<u32>,
    /// Lines at which the native function emits a statement event.
    pub statements: Vec<u32>,
    /// Debug-only native control-flow edges (source site, kind, destination site).
    /// No register, expression, value or executable operation is encoded here.
    pub edges: Vec<[u32; 3]>,
    pub slots: u32,
    pub scope: Scope,
    pub generator: bool,
    pub coroutine: bool,
    pub signature: Signature,
    pub locals: Vec<String>,
    pub globals: Vec<String>,
    pub nonlocals: Vec<String>,
    pub cellvars: Vec<String>,
    pub freevars: Vec<String>,
    pub doc: Option<String>,
    pub annotation_text: Option<String>,
}

/// Flags shared by import statement lowering and the native import operation.
pub mod imports {
    pub const ELIGIBLE: u32 = 1;
    pub const LAZY: u32 = 2;
    pub const ALIASED: u32 = 4;
}

// Each entry becomes a separate native symbol. i32 immediates hold a name,
// constant, bit mask or code index. Operands borrow their slots. Only the
// fresh receiver slot of GetMethod is mutable, distinct from its input.
#[macro_export]
macro_rules! native_ops {
    ($m:ident) => {
        $m! {
            TraceLine(), Copy(a), Constant(), Load(), Store(a), Delete(), Unbind(), OuterStore(a),
            GetAttr(a), GetMethod(a,receiver), SetAttr(a,b), DelAttr(a), GetItem(a,b), SetItem(a,b,c), DelItem(a,b),
            Slice(a,b,c), Unary(a), Binary(a,b), Inplace(a,b), Compare(a,b), Truth(a),
            List(), ListFromTuple(a), DictFromPairs(a), Append(a,b), Extend(a,b), Tuple(a), Dict(), Put(a,b,c), Update(a,b),
            Set(a), AddSet(a,b), Unpack(a), ItemAt(a), Format(a,b), Join(a),
            Iter(a), Next(a), Call(a,b,c), Call0(a), Call1(a,b), Call2(a,b,c),
            Method0(a,b), Method1(a,b,c), Method2(a,b,c,d), Keyword(a,b), Keywords(a,b),
            Function(a,b,c), Class(a,b,c), MakeThunk(a), TypeParameter(a,b,c), TypeAlias(a,b), Comprehension(a,b,c), Import(a,b,c), ImportFrom(a), ImportAll(a),
            Raise(a,b), Reraise(), Assertion(a),
            TakeError(), PushError(a), PopError(), EndCleanup(a), Matches(a,b), Restore(a), Exit(a,b),
            Resume(), Delegate(a), Delegated(), AwaitIter(a), AsyncYield(a), AsyncIter(a), AsyncNext(a),
            MatchSequence(a), MatchLength(a), MatchSuffix(a,b), MatchMapping(a), MatchClass(a,b,c), MatchKeys(a,b),
            PatternRest(a,b), SplitGroup(a,b), MergeGroup(a,b), Annotate(a,b),
            Special(a), Template(a,b), Interpolation(a,b,c)
        }
    };
}

macro_rules! operations {
    ($( $name:ident ( $( $arg:ident ),* ) ),*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Op { $( $name, )* }
        impl Op {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];
            pub fn symbol(self) -> &'static str {
                match self { $( Self::$name => concat!("pyaot_", stringify!($name)), )* }
            }
            pub fn arity(self) -> usize {
                match self { $( Self::$name => 0 $(+ {let _ = stringify!($arg); 1})*, )* }
            }
        }
    };
}
native_ops!(operations);

// Native module names are intentionally explicit. The driver never consults
// site-packages and runtime imports cannot extend this table from disk.
pub const MODULES: &[&str] = &[
    "builtins",
    "sys",
    "unicodedata",
    "posix",
    "os.path",
    "math",
    "math.integer",
    "_math_integer",
    "cmath",
    "_statistics",
    "marshal",
    "_locale",
    "_queue",
    "_json_native",
    "_clock",
    "_signal",
    "binascii",
    "_zlib",
    "_native_hashlib",
    "_asyncio",
    "_native_importlib",
    "_native_warnings",
    "_process_sem",
    "_posixshmem",
    "_stat",
    "_uuid",
    "syslog",
    "_mmap",
    "_native_io",
    "errno",
    "gc",
    "collections.abc",
    "_itertools",
    "_array",
    "_pack",
    "_resource",
    "faulthandler",
    "_tracemalloc",
    "_syntax",
    "_lex",
    "_sqlite_native",
    "_xml_native",
    "_net",
    "_tls",
    "_posixsubprocess",
    "_select",
    "_native_context",
    "_struct",
    "_heapq",
    "_bisect",
    "_operator",
    "_weakref",
    "_functools",
    "atexit",
    "_annotationlib",
    "_typing",
    "abc",
    "_sre",
    "_random",
    "_inspect",
    "_string",
    "string.templatelib",
    "_types",
];

/// Private identifiers are transformed lexically, also inside nested functions.
/// Attribute strings passed to getattr/setattr remain untouched.
pub fn mangle<'n>(class: &str, name: &'n str) -> std::borrow::Cow<'n, str> {
    let cls = class.trim_start_matches('_');
    if cls.is_empty() || !name.starts_with("__") || name.ends_with("__") || name.contains('.') {
        name.into()
    } else {
        format!("_{cls}{name}").into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_tag_boundaries() {
        for value in [INT_MIN, -1, 0, 1, INT_MAX] {
            let tagged = tag_int(value).unwrap();
            assert_ne!(tagged & 1, 0);
            assert_eq!((tagged as i64) >> 1, value);
        }
        assert!(tag_int(INT_MIN - 1).is_none());
        assert!(tag_int(INT_MAX + 1).is_none());
    }
}
