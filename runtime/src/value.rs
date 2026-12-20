use super::*;
use std::{fmt, marker::PhantomData};

// Odd words are signed 63-bit integers. Small even words are singletons.
// All other words own exactly one strong Rc allocation. PhantomData enforces
// the same thread affinity as Rc even though LLVM only sees a machine word.
#[repr(transparent)]
pub(crate) struct V(u64, PhantomData<Rc<Obj>>);
const _: () = assert!(std::mem::size_of::<V>() == 8 && std::mem::align_of::<Obj>() >= 2);

impl Clone for V {
    fn clone(&self) -> Self {
        if self.is_heap() {
            // SAFETY: self owns a strong count created by Rc::into_raw.
            unsafe { Rc::increment_strong_count(self.ptr()) };
        }
        Self(self.0, PhantomData)
    }
}
impl Drop for V {
    fn drop(&mut self) {
        if self.is_heap() {
            // SAFETY: each owning handle is consumed here exactly once.
            unsafe { gc::release(self.ptr()) };
        }
    }
}
impl Default for V {
    fn default() -> Self {
        Self::NONE
    }
}
impl fmt::Debug for V {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{} @0x{:x}>", self.type_name(), self.0)
    }
}
// A native slot has different descriptor and bound method types. A static
// allocator remains a built-in function even when read from its owner.
fn native_kind(symbol: &str, bound: bool) -> &'static str {
    let Some(raw) = symbol.strip_prefix('@') else {
        return "builtin_function_or_method";
    };
    let name = raw.rsplit(':').next().unwrap();
    if matches!(name, "__new__" | "__type_new__") {
        return "builtin_function_or_method";
    }
    if name.starts_with("__")
        && name.ends_with("__")
        && !matches!(
            name,
            "__class_getitem__"
                | "__instancecheck__"
                | "__subclasscheck__"
                | "__init_subclass__"
                | "__subclasshook__"
                | "__reduce__"
                | "__reduce_ex__"
                | "__getstate__"
                | "__format__"
                | "__sizeof__"
                | "__dir__"
                | "__getnewargs__"
                | "__replace__"
                | "__reversed__"
                | "__getitem__"
        )
    {
        if bound {
            "method-wrapper"
        } else {
            "wrapper_descriptor"
        }
    } else if bound {
        "builtin_function_or_method"
    } else {
        "method_descriptor"
    }
}
fn has_getset_descriptor(owner: &V, name: &str) -> bool {
    if name == "__weakref__" {
        return true;
    }
    match owner.class_name() {
        Some("BaseException") => name != "__suppress_context__",
        Some("OSError") => name == "characters_written",
        Some(
            "BytesIO"
            | "StringIO"
            | "_TextIOBase"
            | "cell"
            | "builtin_function_or_method"
            | "ParamSpec"
            | "TypeVar"
            | "TypeVarTuple"
            | "TypeAliasType",
        ) => true,
        Some("Pattern") => name == "groupindex",
        Some("Match") => matches!(name, "regs" | "lastindex" | "lastgroup"),
        Some("object" | "float" | "int" | "type" | "memoryview" | "generator") => true,
        Some("function") => !matches!(name, "__globals__" | "__builtins__" | "__closure__"),
        Some("property") => matches!(name, "__name__" | "__isabstractmethod__"),
        Some("code") => matches!(
            name,
            "co_varnames" | "co_freevars" | "co_cellvars" | "co_code"
        ),
        Some("frame") => name != "f_trace_lines",
        Some("traceback") => matches!(name, "tb_next" | "tb_lineno"),
        Some("coroutine") => name != "cr_origin",
        Some("async_generator") => name != "ag_running",
        _ => false,
    }
}
impl V {
    pub const UNBOUND: Self = Self(abi::UNBOUND, PhantomData);
    pub const NONE: Self = Self(abi::NONE, PhantomData);
    pub const TRUE: Self = Self(abi::TRUE, PhantomData);
    pub const FALSE: Self = Self(abi::FALSE, PhantomData);
    pub const END: Self = Self(abi::END, PhantomData);
    pub const NOT_IMPL: Self = Self(abi::NOT_IMPLEMENTED, PhantomData);
    pub const ERROR: Self = Self(abi::ERROR, PhantomData);
    pub fn ellipsis() -> Self {
        Self(abi::ELLIPSIS, PhantomData)
    }
    pub fn id(&self) -> u64 {
        self.0
    }
    pub fn identical(&self, b: &V) -> bool {
        self.0 == b.0
    }
    pub fn is_none(&self) -> bool {
        self.0 == abi::NONE
    }
    pub fn is_unbound(&self) -> bool {
        self.0 == abi::UNBOUND
    }
    pub fn is_heap(&self) -> bool {
        self.0 > abi::ELLIPSIS && self.0 & 1 == 0
    }
    fn ptr(&self) -> *const Obj {
        std::ptr::with_exposed_provenance(self.0 as usize)
    }
    pub fn downgrade(&self) -> std::rc::Weak<Obj> {
        assert!(self.is_heap());
        // SAFETY: self retains the owning count. The temporary wrapper never
        // decrements that count and is only used to make a weak handle.
        let rc = std::mem::ManuallyDrop::new(unsafe { Rc::from_raw(self.ptr()) });
        Rc::downgrade(&rc)
    }
    pub fn obj(&self) -> Option<&Obj> {
        // SAFETY: non-immediate values point into a live Rc, kept alive by self.
        if self.is_heap() {
            Some(unsafe { &*self.ptr() })
        } else {
            None
        }
    }
    pub fn new(obj: Obj) -> Self {
        Self::allocate(obj, true)
    }
    // Compiler activation maps are private. locals() makes a separately
    // traced Python mapping and frame.f_locals exposes a live proxy.
    pub fn local_storage() -> Self {
        Self::allocate(Obj::Dict(Box::default(), false), false)
    }
    fn allocate(obj: Obj, visible: bool) -> Self {
        let tracked = obj.tracked();
        let rc = Rc::new(obj);
        gc::allocated();
        if tracked {
            gc::track(&rc);
        }
        let value = Self::from_rc(rc);
        if visible && allocations::enabled() {
            allocations::allocate(&value)
        }
        value
    }
    pub fn from_rc(rc: Rc<Obj>) -> Self {
        Self(Rc::into_raw(rc).expose_provenance() as u64, PhantomData)
    }
    pub fn range(start: BigInt, stop: BigInt, step: BigInt) -> Self {
        Self::new(Obj::Range(Box::new([start, stop, step])))
    }
    pub fn bool(b: bool) -> Self {
        if b { Self::TRUE } else { Self::FALSE }
    }
    pub fn int(x: i64) -> Self {
        match abi::tag_int(x) {
            Some(n) => Self(n, PhantomData),
            None => Self::new(Obj::Big(x.into())),
        }
    }
    pub fn big(x: BigInt) -> Self {
        match x.to_i64().and_then(abi::tag_int) {
            Some(n) => Self(n, PhantomData),
            None => Self::new(Obj::Big(x)),
        }
    }
    pub fn small(&self) -> Option<i64> {
        match self.0 {
            abi::TRUE => Some(1),
            abi::FALSE => Some(0),
            n if n & 1 == 1 => Some((n as i64) >> 1),
            _ => None,
        }
    }
    pub fn integer(&self) -> Option<BigInt> {
        if let Some(x) = self.small() {
            Some(x.into())
        } else if let Some(Obj::Big(n)) = self.obj() {
            Some(n.clone())
        } else {
            None
        }
    }
    pub fn as_i64(&self) -> Py<i64> {
        if let Some(inner) = self.payload() {
            return inner.as_i64();
        }
        if let Some(n) = self.small() {
            return Ok(n);
        }
        if let Some(Obj::Big(n)) = self.obj() {
            return n
                .to_i64()
                .ok_or_else(|| overflow("Python int too large to convert to C long"));
        }
        Err(ty(format!(
            "'{}' object cannot be interpreted as an integer",
            self.type_name()
        )))
    }
    pub fn is_int(&self) -> bool {
        self.small().is_some() || matches!(self.obj(), Some(Obj::Big(_)))
    }
    pub fn is_float(&self) -> bool {
        matches!(self.obj(), Some(Obj::Float(_)))
    }
    pub fn is_num(&self) -> bool {
        self.is_int() || self.is_float()
    }
    pub fn float(x: f64) -> Self {
        Self::new(Obj::Float(x))
    }
    pub fn complex(x: f64, y: f64) -> Self {
        Self::new(Obj::Complex(x, y))
    }
    pub fn as_f64(&self) -> Py<f64> {
        if let Some(inner) = self.payload() {
            return inner.as_f64();
        }
        if let Some(n) = self.small() {
            return Ok(n as f64);
        }
        match self.obj() {
            Some(Obj::Big(n)) => n
                .to_f64()
                .filter(|f| f.is_finite())
                .ok_or_else(|| overflow("int too large to convert to float")),
            Some(Obj::Float(f)) => Ok(*f),
            _ => Err(ty(format!("must be real number, not {}", self.type_name()))),
        }
    }
    pub fn str(t: impl AsRef<str>) -> Self {
        Self::new(Obj::Str(IndexedText::from(Rc::<str>::from(t.as_ref()))))
    }
    pub fn text(&self) -> Option<&str> {
        if let Some(Obj::Str(s)) = self.storage().obj() {
            Some(s)
        } else {
            None
        }
    }
    pub fn attribute_name(&self) -> Py<&str> {
        self.text().ok_or_else(|| {
            ty(format!(
                "attribute name must be string, not '{}'",
                self.type_name()
            ))
        })
    }
    pub fn as_str(&self) -> Py<&str> {
        self.text()
            .ok_or_else(|| ty(format!("expected str, got {}", self.type_name())))
    }
    pub fn bytes(b: Vec<u8>) -> Self {
        Self::new(Obj::Bytes(b.into()))
    }
    pub fn list(v: Vec<V>) -> Self {
        Self::new(Obj::List(RefCell::new(v)))
    }
    pub fn tuple(v: Vec<V>) -> Self {
        if !v.is_empty() {
            return Self::new(Obj::Tuple(TupleData {
                values: v,
                custom_hash: Cell::new(None),
            }));
        }
        // Reuse the empty tuple while it is observable. A weak cache avoids
        // retaining the allocation after a runtime has shut down.
        thread_local! {static EMPTY:RefCell<std::rc::Weak<Obj>>=const{RefCell::new(std::rc::Weak::new())};}
        EMPTY.with(|slot| {
            if let Some(rc) = slot.borrow().upgrade() {
                return Self::from_rc(rc);
            }
            let value = Self::new(Obj::Tuple(TupleData {
                values: v,
                custom_hash: Cell::new(None),
            }));
            slot.replace(value.downgrade());
            value
        })
    }
    pub fn dict() -> Self {
        Self::new(Obj::Dict(Box::default(), false))
    }
    pub fn set(frozen: bool) -> Self {
        Self::new(Obj::Set(Box::default(), frozen))
    }
    pub fn native(n: impl Into<String>) -> Self {
        Self::new(Obj::Native(n.into()))
    }
    pub fn bound(f: V, o: V) -> Self {
        Self::new(Obj::Bound(f, o))
    }
    pub fn builtin_method(n: &str, o: &V) -> Self {
        Self::bound(Self::native(format!("@{n}")), o.clone())
    }
    pub fn type_name(&self) -> std::borrow::Cow<'_, str> {
        use std::borrow::Cow;
        Cow::Borrowed(match self.0 {
            abi::TRUE | abi::FALSE => "bool",
            abi::NONE => "NoneType",
            abi::NOT_IMPLEMENTED => "NotImplementedType",
            abi::ELLIPSIS => "ellipsis",
            x if x & 1 != 0 => "int",
            _ => match self.obj() {
                None => "<internal>",
                Some(o) => match o {
                    Obj::Big(_) => "int",
                    Obj::Float(_) => "float",
                    Obj::Complex(..) => "complex",
                    Obj::Str(_) => "str",
                    Obj::Bytes(_) => "bytes",
                    Obj::ByteArray(_) => "bytearray",
                    Obj::Memory(_) => "memoryview",
                    Obj::BufferExport { .. } => "_buffer_wrapper",
                    Obj::List(_) => "list",
                    Obj::Tuple(_) => "tuple",
                    Obj::Dict(_, false) => "dict",
                    Obj::Dict(_, true) => "frozendict",
                    Obj::Set(_, false) => "set",
                    Obj::Set(_, true) => "frozenset",
                    Obj::Range(..) => "range",
                    Obj::Slice(..) => "slice",
                    Obj::Cell(_) => "cell",
                    Obj::Function(_) => "function",
                    Obj::Class(c) if c.meta.borrow().is_none() => "type",
                    Obj::Class(c) => {
                        return Cow::Owned(
                            c.meta.borrow().class_name().unwrap_or("type").to_owned(),
                        );
                    }
                    Obj::Member(owner, name, usize::MAX) if has_getset_descriptor(owner, name) => {
                        "getset_descriptor"
                    }
                    Obj::Member(..) => "member_descriptor",
                    Obj::Proxy(_) => "mappingproxy",
                    Obj::FrameLocals(_) => "FrameLocalsProxy",
                    Obj::WeakRef(r) => r.kind(),
                    Obj::Native(n) => native_kind(n, false),
                    Obj::Bound(f, _) => {
                        if let Some(Obj::Native(n)) = f.obj() {
                            native_kind(n, true)
                        } else {
                            "method"
                        }
                    }
                    Obj::Instance { class, .. } => {
                        return Cow::Owned(
                            class.borrow().class_name().unwrap_or("object").to_owned(),
                        );
                    }
                    Obj::Super(..) => "super",
                    Obj::Static(..) => "staticmethod",
                    Obj::ClassMethod(f, _) if matches!(f.obj(),Some(Obj::Native(n)) if n.starts_with('@')) => {
                        "classmethod_descriptor"
                    }
                    Obj::ClassMethod(..) => "classmethod",
                    Obj::Property(..) => "property",
                    Obj::Exception(f) => &f.name,
                    Obj::Module { class, .. } if !class.borrow().is_none() => {
                        return Cow::Owned(
                            class.borrow().class_name().unwrap_or("module").to_owned(),
                        );
                    }
                    Obj::Module { .. } => "module",
                    Obj::Env(_) => "<scope>",
                    Obj::Iter(it) => it.kind,
                    Obj::View(_, kind, ordered) => {
                        if *ordered {
                            match kind {
                                View::Keys => "odict_keys",
                                View::Values => "odict_values",
                                View::Items => "odict_items",
                            }
                        } else {
                            kind.name()
                        }
                    }
                    Obj::Generator(g) => g.name(),
                    Obj::File(f) => &f.kind,
                    Obj::Queue(_) => "SimpleQueue",
                    Obj::Lazy(..) => "lazy_import",
                    Obj::Deferred(_) => "<deferred>",
                    Obj::Pattern(..) => "Pattern",
                    Obj::Random(_) => "Random",
                    Obj::Tls(_) => "_TLSHandle",
                    Obj::Sql(_) => "_SQLiteHandle",
                    Obj::Xml(_) => "_NativeXMLParser",
                    Obj::Packed(_) => "_PackedStream",
                    Obj::Semaphore(_) => "_ProcessSemaphore",
                    Obj::Mapped(_) => "_MappedFile",
                    Obj::ZStream(_) => "_ZStream",
                    Obj::Hash(_) => "HASH",
                    Obj::Future(f) => {
                        if f.borrow().task {
                            "Task"
                        } else {
                            "Future"
                        }
                    }
                    Obj::Await(a) => a.borrow().kind(),
                    Obj::Yielded(_) => "<async_generator_yield>",
                    Obj::Partial(..) => "partial",
                    Obj::Record { kind, .. } => kind,
                    Obj::Code { .. } => "code",
                    Obj::Sentinel(s) if s == "Placeholder" => "_PlaceholderType",
                    Obj::Sentinel(s) if s == "typing.NoDefault" => "NoDefaultType",
                    Obj::Sentinel(_) => "sentinel",
                },
            },
        })
    }
    pub fn allows_dict(&self) -> bool {
        !matches!(self.obj(),Some(Obj::Instance{class,..}) if matches!(class.borrow().obj(),Some(Obj::Class(c)) if !c.has_dict))
    }
    pub fn class_name(&self) -> Option<&str> {
        match self.obj() {
            Some(Obj::Class(c)) => Some(&c.name),
            _ => None,
        }
    }
    pub fn is_user(&self) -> bool {
        matches!(self.obj(), Some(Obj::Instance { .. }))
            || matches!(self.obj(),Some(Obj::Module{class,..}) if !class.borrow().is_none())
    }
    pub fn as_list(&self) -> Py<&RefCell<Vec<V>>> {
        if let Some(Obj::List(l)) = self.obj() {
            Ok(l)
        } else {
            Err(ty("expected list"))
        }
    }
    pub fn map(&self) -> Py<&Map> {
        match self.storage().obj() {
            Some(Obj::Dict(m, _) | Obj::Set(m, _)) => Ok(m),
            _ => Err(ty("expected a mapping")),
        }
    }
    pub fn is_dict(&self) -> bool {
        matches!(self.obj(), Some(Obj::Dict(..)))
    }
    pub fn set_view(&self) -> bool {
        matches!(self.obj(), Some(Obj::View(_, View::Keys | View::Items, _)))
    }
    pub fn is_set(&self) -> bool {
        matches!(self.obj(), Some(Obj::Set(..)))
    }
    pub fn as_env(&self) -> &Env {
        let Some(Obj::Env(e)) = self.obj() else {
            unreachable!("invalid native scope")
        };
        e
    }
    pub fn fault(&self) -> Option<&Fault> {
        if let Some(Obj::Exception(e)) = self.obj() {
            Some(e)
        } else {
            None
        }
    }
    pub fn is_unsupported(&self) -> bool {
        self.fault()
            .is_some_and(|e| e.class.is_none() && e.name == "Unsupported")
    }
    pub fn is_err(&self, name: &str) -> bool {
        let Some(e) = self.fault() else { return false };
        if let Some(Obj::Class(c)) = e.class.obj() {
            return (c.builtin && c.name == name)
                || c.mro
                    .borrow()
                    .iter()
                    .any(|b| matches!(b.obj(),Some(Obj::Class(k)) if k.builtin&&k.name==name));
        }
        if e.name == name || name == "BaseExceptionGroup" && e.name == "ExceptionGroup" {
            return true;
        }
        // Native helpers may create an exception before a VM class is attached.
        let mut current = e.name.as_str();
        while let Some((_, base)) = crate::fault::EXCEPTIONS
            .iter()
            .find(|(kind, _)| *kind == current)
        {
            if *base == name {
                return true;
            }
            current = base;
        }
        false
    }
    // Snapshot the dictionary handle. User callbacks can replace __dict__
    // and re-enter attribute lookup, so no RefCell guard escapes this method.
    pub fn expose_attrs(&self) -> Option<V> {
        if let Some(Obj::Instance { dict_exposed, .. }) = self.obj() {
            dict_exposed.set(true)
        }
        if let Some(fault) = self.fault() {
            fault.dict_exposed.set(true);
        }
        self.attrs()
    }
    pub fn attrs(&self) -> Option<V> {
        Some(match self.obj()? {
            Obj::Static(_, attrs) | Obj::ClassMethod(_, attrs) => attrs.clone(),
            Obj::Instance { attrs, .. } => attrs.borrow().clone(),
            Obj::Future(f) => f.borrow().attrs.clone(),
            Obj::Code { attrs, .. }
            | Obj::Module { attrs, .. }
            | Obj::Record { attrs, .. }
            | Obj::Pattern(_, attrs) => attrs.clone(),
            Obj::File(f) => f.attrs.clone(),
            Obj::Partial(state) => state.borrow().attrs.clone(),
            Obj::Function(f) => f.attrs.borrow().clone(),
            Obj::Class(c) => c.attrs.clone(),
            Obj::Exception(e) => e.fields(),
            _ => return None,
        })
    }
}
#[derive(Clone)]
pub struct PartialData {
    pub func: V,
    pub args: V,
    pub keywords: V,
    pub attrs: V,
}
pub(crate) struct TupleData {
    values: Vec<V>,
    pub custom_hash: Cell<Option<i64>>,
}
impl std::ops::Deref for TupleData {
    type Target = Vec<V>;
    fn deref(&self) -> &Self::Target {
        &self.values
    }
}
impl<'a> IntoIterator for &'a TupleData {
    type Item = &'a V;
    type IntoIter = std::slice::Iter<'a, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.values.iter()
    }
}
pub enum Obj {
    Big(BigInt),
    Float(f64),
    Complex(f64, f64),
    Str(IndexedText),
    Bytes(Rc<[u8]>),
    ByteArray(buffer::ByteArray),
    Memory(Box<buffer::Memory>),
    BufferExport {
        source: RefCell<V>,
        view: RefCell<V>,
        temporary: bool,
    },
    Queue(RefCell<std::collections::VecDeque<V>>),
    List(RefCell<Vec<V>>),
    Tuple(TupleData),
    Dict(Box<Map>, bool),
    Set(Box<Map>, bool),
    Range(Box<[BigInt; 3]>),
    Slice(V, V, V),
    Cell(RefCell<V>),
    Env(Env),
    Code {
        index: u32,
        attrs: V,
    },
    Function(Function),
    Native(String),
    Bound(V, V),
    Class(Box<Class>),
    Instance {
        class: RefCell<V>,
        attrs: RefCell<V>,
        slots: V,
        payload: V,
        dict_exposed: Cell<bool>,
        finalized: Cell<bool>,
    },
    Member(V, String, usize),
    Proxy(V),
    FrameLocals(V),
    WeakRef(gc::weak::Reference),
    Property(V),
    Static(V, V),
    ClassMethod(V, V),
    Super(RefCell<[V; 3]>),
    Exception(Box<Fault>),
    Module {
        name: String,
        attrs: V,
        class: RefCell<V>,
    },
    Lazy(String, Option<String>),
    Iter(Box<iter::IterCell>),
    View(V, View, bool),
    Pattern(Box<stdlib::re::Pattern>, V),
    Random(Box<RefCell<stdlib::random::Mt>>),
    Deferred(V),
    Xml(stdlib::xml::Parser),
    Tls(Box<stdlib::tls::Resource>),
    Sql(Box<stdlib::sqlite::Resource>),
    Packed(Box<RefCell<stdlib::compress::Engine>>),
    Semaphore(stdlib::semaphore::Semaphore),
    Mapped(Box<stdlib::mmap::Mapped>),
    ZStream(Box<RefCell<stdlib::deflate::Stream>>),
    Hash(Box<RefCell<stdlib::hash::State>>),
    Generator(Box<Generator>),
    Future(Box<RefCell<tasks::Future>>),
    Await(RefCell<tasks::Await>),
    Yielded(V),
    File(Box<Stream>),
    Partial(RefCell<PartialData>),
    Record {
        kind: String,
        attrs: V,
    },
    Sentinel(String),
}

pub struct Env {
    pub vars: V,
    pub cells: V,
    pub parent: V,
    pub globals: V,
    pub builtins: V,
    pub code: u32,
}
pub struct Function {
    pub code: Cell<u32>,
    pub closure: RefCell<V>,
    pub metadata: V,
    pub attrs: RefCell<V>,
}
pub struct Class {
    pub name: String,
    pub py_name: RefCell<V>,
    pub qualname: RefCell<V>,
    pub meta: RefCell<V>,
    pub has_finalizer: Cell<bool>,
    pub weak_refs: bool,
    pub has_dict: bool,
    pub slots: usize,
    pub slot_names: Vec<String>,
    pub attrs: V,
    pub base_tuple: RefCell<V>,
    pub bases: RefCell<Vec<V>>,
    pub mro: RefCell<Vec<V>>,
    pub mro_index: Cell<usize>,
    pub mro_epoch: Cell<u64>,
    pub mro_tuple: RefCell<V>,
    pub builtin: bool,
    pub immutable: Cell<bool>,
}
#[derive(Clone, PartialEq, Eq)]
pub enum Key {
    Small(i64),
    Int(BigInt),
    Float(u64),
    Str(Rc<str>),
    Bytes(Rc<[u8]>),
    Tuple(Vec<Key>),
    Complex(u64, u64),
    Id(u64),
    Custom(i64, u64),
}
#[derive(Default)]
pub struct Map {
    pub pairs: RefCell<IndexMap<Key, (V, V)>>,
    pub epoch: Cell<u64>,
    pub custom: Cell<bool>,
    pub frozen_hash: Cell<Option<i64>>,
    // Dense positions are implicit until an interior key is deleted.
    pub order: RefCell<Option<Vec<usize>>>,
    pub extent: Cell<usize>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum View {
    Keys,
    Values,
    Items,
}
impl View {
    fn name(&self) -> &'static str {
        match self {
            Self::Keys => "dict_keys",
            Self::Items => "dict_items",
            Self::Values => "dict_values",
        }
    }
}

#[derive(Clone)]
pub enum IteratorState {
    Matches(Box<stdlib::re::Cursor>),
    Format(Rc<str>, usize, bool),
    Graphemes(pyaot_unicode::Graphemes, usize, V),
    Sequence {
        source: V,
        pos: usize,
        reverse: bool,
    },
    Range {
        next: BigInt,
        stop: BigInt,
        step: BigInt,
    },
    SmallRange {
        next: i64,
        stop: i64,
        step: i64,
    },
    Mapping {
        source: V,
        pos: usize,
        size: usize,
        remaining: usize,
        view: View,
        reverse: bool,
        ordered_epoch: Option<u64>,
    },
    Enumerate(V, BigInt),
    Map(V, Vec<V>, bool),
    Filter(V, V),
    Zip(Vec<V>, bool),
    Call(V, V),
    Count(V, V),
    Repeat(V, Option<usize>),
    Tool(Box<iter::Tool>),
    Done,
}
pub struct Generator {
    pub frame_id: u64,
    pub code: V,
    pub names: RefCell<[V; 2]>,
    pub origin: V,
    pub awaiting: Cell<bool>,
    pub iterable_coroutine: bool,
    pub coroutine: bool,
    pub asynchronous: bool,
    pub async_finalizer: RefCell<Option<V>>,
    pub running: Cell<bool>,
    pub started: Cell<bool>,
    pub finalized: Cell<bool>,
    pub state: RefCell<Option<Activation>>,
    pub result: RefCell<V>,
}
impl Generator {
    pub fn name(&self) -> &'static str {
        if self.asynchronous {
            "async_generator"
        } else if self.coroutine {
            "coroutine"
        } else {
            "generator"
        }
    }
}
pub struct Activation {
    pub frame: Frame,
    pub registers: Box<[V]>,
}
pub enum Access {
    Stdin,
    Stdout,
    Stderr,
    File(std::io::BufReader<descriptors::ManagedFile>),
    Memory(std::io::Cursor<Vec<u8>>),
    Text { data: Vec<u32>, pos: usize },
}
pub struct Stream {
    pub attrs: V,
    pub buffer: std::cell::OnceCell<V>,
    pub text: textio::State,
    pub fd_name: Option<i32>,
    pub byte_name: Option<Vec<u8>>,
    pub exports: Cell<usize>,
    pub kind: String,
    pub name: String,
    pub mode: String,
    pub binary: bool,
    pub io: Rc<RefCell<Option<Access>>>,
    pub encoding: String,
    pub errors: String,
    pub newline: Cell<textio::Newline>,
    pub newlines: Cell<u8>,
}
