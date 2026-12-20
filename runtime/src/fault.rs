use super::*;
mod groups;
mod members;
mod protocol;
#[derive(Clone)]
pub struct Location {
    pub stopped: Option<u32>,
    pub scope: V,
    pub file: String,
    pub name: String,
    pub line: u32,
    pub lasti: i64,
    pub frame: u64,
}
pub struct Fault {
    pub name: String,
    pub class: V,
    pub slots: V,
    pub args: RefCell<V>,
    pub group: Option<(V, V)>,
    pub group_repr: Option<String>,
    pub traceback: RefCell<V>,
    pub reflected: Cell<usize>,
    pub attrs: RefCell<V>,
    pub dict_exposed: Cell<bool>,
    pub members: RefCell<V>,
    pub trace: RefCell<Vec<Location>>,
    pub cause: RefCell<V>,
    pub context: RefCell<V>,
    pub suppress: Cell<bool>,
    pub finalized: Cell<bool>,
}
impl Fault {
    pub fn fields(&self) -> V {
        self.attrs.borrow().clone()
    }
    pub fn make(name: &str, class: V, args: Vec<V>) -> V {
        Self::build(name, class, args, None, None)
    }
    pub fn build(
        name: &str,
        class: V,
        args: Vec<V>,
        group: Option<(V, V)>,
        group_repr: Option<String>,
    ) -> V {
        let slots = match class.obj() {
            Some(Obj::Class(cls)) if cls.slots != 0 => V::list(vec![V::END; cls.slots]),
            _ => V::NONE,
        };
        let ex = V::new(Obj::Exception(Box::new(Self {
            name: name.into(),
            class,
            slots,
            args: RefCell::new(V::tuple(args)),
            group,
            group_repr,
            traceback: RefCell::new(V::UNBOUND),
            reflected: Cell::new(0),
            attrs: RefCell::new(V::dict()),
            dict_exposed: Cell::new(false),
            members: RefCell::default(),
            trace: RefCell::new(vec![]),
            cause: RefCell::default(),
            context: RefCell::default(),
            suppress: Cell::new(false),
            finalized: Cell::new(false),
        })));
        if matches!(
            name,
            "StopIteration"
                | "SystemExit"
                | "ImportError"
                | "ModuleNotFoundError"
                | "ImportCycleError"
        ) || !ex.fault().unwrap().class.is_none()
        {
            ex.fault().unwrap().init_payload(&ex);
        }
        ex
    }
    pub fn add_note(&self, note: V) -> Py<()> {
        let notes = self.fields().attr("__notes__").unwrap_or_else(|| {
            let notes = V::list(vec![]);
            self.fields().put("__notes__", notes.clone());
            notes
        });
        notes.as_list()?.borrow_mut().push(note);
        Ok(())
    }
    pub fn arguments(&self) -> Vec<V> {
        let args = self.args.borrow();
        let Some(Obj::Tuple(items)) = args.obj() else {
            return vec![];
        };
        items.to_vec()
    }
    pub fn first(&self) -> V {
        let args = self.args.borrow();
        if let Some(Obj::Tuple(items)) = args.obj() {
            items.first().cloned().unwrap_or_default()
        } else {
            V::NONE
        }
    }
}
pub fn err(name: &str, message: impl AsRef<str>) -> V {
    Fault::make(name, V::NONE, vec![V::str(message)])
}
pub fn undefined_name(name: &str) -> V {
    let e = err("NameError", format!("name '{name}' is not defined"));
    e.fault().unwrap().members().put("name", V::str(name));
    e
}
pub fn ty(s: impl AsRef<str>) -> V {
    err("TypeError", s)
}
pub fn value_error(s: impl AsRef<str>) -> V {
    err("ValueError", s)
}
pub fn index_error(s: impl AsRef<str>) -> V {
    err("IndexError", s)
}
pub fn overflow(s: impl AsRef<str>) -> V {
    err("OverflowError", s)
}
pub fn unsupported(s: impl AsRef<str>) -> V {
    err("Unsupported", s)
}
pub fn attr_error(v: &V, n: &str) -> V {
    let message = if let Some(name) = v.class_name() {
        format!("type object '{name}' has no attribute '{n}'")
    } else {
        format!("'{}' object has no attribute '{n}'", v.type_name())
    };
    attr_error_message(v, n, message)
}
pub(crate) fn attr_error_message(v: &V, n: &str, message: String) -> V {
    let e = err("AttributeError", message);
    let attrs = e.fault().unwrap().members();
    attrs.put("name", V::str(n));
    attrs.put("obj", v.clone());
    e
}
fn os_class(code: i32) -> &'static str {
    match code {
        libc::EAGAIN | libc::EALREADY | libc::EINPROGRESS => "BlockingIOError",
        libc::ECHILD => "ChildProcessError",
        libc::ESRCH => "ProcessLookupError",
        libc::ECONNREFUSED => "ConnectionRefusedError",
        libc::ECONNRESET => "ConnectionResetError",
        libc::ECONNABORTED => "ConnectionAbortedError",
        libc::EINTR => "InterruptedError",
        libc::ENOENT => "FileNotFoundError",
        libc::EACCES | libc::EPERM => "PermissionError",
        libc::EEXIST => "FileExistsError",
        libc::EISDIR => "IsADirectoryError",
        libc::ENOTDIR => "NotADirectoryError",
        libc::EPIPE | libc::ESHUTDOWN => "BrokenPipeError",
        libc::ETIMEDOUT => "TimeoutError",
        _ => "OSError",
    }
}
fn os_fields(ex: &V, args: &[V]) {
    if !(2..=5).contains(&args.len()) {
        return;
    }
    let f = ex.fault().unwrap();
    let fields = f.members();
    fields.put("errno", args[0].clone());
    fields.put("strerror", args[1].clone());
    if let Some(file) = args.get(2) {
        if ex.is_err("BlockingIOError") && file.storage().is_int() {
            if file.integer().and_then(|n| n.to_i64()) != Some(-1) {
                fields.put("characters_written", file.clone());
            }
        } else if !file.is_none() {
            fields.put("filename", file.clone());
            if let Some(other) = args.get(4) {
                fields.put("filename2", other.clone());
            }
            f.args.replace(V::tuple(args[..2].to_vec()));
        }
    }
}
pub fn os_error(e: std::io::Error) -> V {
    let Some(code) = e.raw_os_error() else {
        return err("OSError", e.to_string());
    };
    let message = e.to_string();
    let text = message
        .strip_suffix(&format!(" (os error {code})"))
        .unwrap_or(&message);
    let args = [V::int(code.into()), V::str(text)];
    let ex = Fault::make(os_class(code), V::NONE, args.to_vec());
    os_fields(&ex, &args);
    ex
}
pub const EXCEPTIONS: &[(&str, &str)] = &[
    ("BaseException", "object"),
    ("SystemExit", "BaseException"),
    ("KeyboardInterrupt", "BaseException"),
    ("GeneratorExit", "BaseException"),
    ("CancelledError", "BaseException"),
    ("BaseExceptionGroup", "BaseException"),
    ("Exception", "BaseException"),
    ("ExceptionGroup", "Exception"),
    ("InvalidStateError", "Exception"),
    ("PatternError", "Exception"),
    ("StopIteration", "Exception"),
    ("StopAsyncIteration", "Exception"),
    ("ArithmeticError", "Exception"),
    ("FloatingPointError", "ArithmeticError"),
    ("OverflowError", "ArithmeticError"),
    ("ZeroDivisionError", "ArithmeticError"),
    ("AssertionError", "Exception"),
    ("AttributeError", "Exception"),
    ("BufferError", "Exception"),
    ("EOFError", "Exception"),
    ("ImportError", "Exception"),
    ("ImportCycleError", "ImportError"),
    ("ModuleNotFoundError", "ImportError"),
    ("LookupError", "Exception"),
    ("IndexError", "LookupError"),
    ("KeyError", "LookupError"),
    ("MemoryError", "Exception"),
    ("NameError", "Exception"),
    ("UnboundLocalError", "NameError"),
    ("OSError", "Exception"),
    ("BlockingIOError", "OSError"),
    ("FileNotFoundError", "OSError"),
    ("FileExistsError", "OSError"),
    ("IsADirectoryError", "OSError"),
    ("NotADirectoryError", "OSError"),
    ("PermissionError", "OSError"),
    ("ConnectionError", "OSError"),
    ("BrokenPipeError", "ConnectionError"),
    ("TimeoutError", "OSError"),
    ("ReferenceError", "Exception"),
    ("RuntimeError", "Exception"),
    ("SystemError", "Exception"),
    ("PythonFinalizationError", "RuntimeError"),
    ("NotImplementedError", "RuntimeError"),
    ("RecursionError", "RuntimeError"),
    ("SyntaxError", "Exception"),
    ("TypeError", "Exception"),
    ("ValueError", "Exception"),
    ("UnicodeError", "ValueError"),
    ("UnicodeEncodeError", "UnicodeError"),
    ("UnicodeDecodeError", "UnicodeError"),
    ("JSONDecodeError", "ValueError"),
    ("Warning", "Exception"),
    ("UserWarning", "Warning"),
    ("PendingDeprecationWarning", "Warning"),
    ("ImportWarning", "Warning"),
    ("EncodingWarning", "Warning"),
    ("FutureWarning", "Warning"),
    ("SyntaxWarning", "Warning"),
    ("UnicodeWarning", "Warning"),
    ("ResourceWarning", "Warning"),
    ("BytesWarning", "Warning"),
    ("UnicodeTranslateError", "UnicodeError"),
    ("ConnectionAbortedError", "ConnectionError"),
    ("ConnectionRefusedError", "ConnectionError"),
    ("ConnectionResetError", "ConnectionError"),
    ("ProcessLookupError", "OSError"),
    ("InterruptedError", "OSError"),
    ("ChildProcessError", "OSError"),
    ("_IncompleteInputError", "SyntaxError"),
    ("IndentationError", "SyntaxError"),
    ("TabError", "IndentationError"),
    ("DeprecationWarning", "Warning"),
    ("RuntimeWarning", "Warning"),
    ("StatisticsError", "ValueError"),
    ("Unsupported", "BaseException"),
];
impl Vm {
    pub fn exception(&mut self, v: &V) -> Py {
        if v.fault().is_some() {
            return Ok(v.clone());
        }
        if v.class_name().is_some() && self.subtype(v, &self.builtin("BaseException")?) {
            return self.exception_instance(v, &[]);
        }
        Err(ty("exceptions must derive from BaseException"))
    }
    fn exception_instance(&mut self, cls: &V, values: &[V]) -> Py {
        let instance = self.call(cls, values, &Kw::new())?;
        if instance.fault().is_none() {
            return Err(ty(format!(
                "calling {} should have returned an instance of BaseException, not {}",
                self.repr(cls)?,
                instance.type_name()
            )));
        }
        Ok(instance)
    }
    // Invalid arguments are rejected by the caller. Errors raised while
    // constructing the exception must instead be thrown into the generator.
    pub fn throw_argument(&mut self, method: &str, args: &[V]) -> Py {
        arity(method, args, 1, 3)?;
        if args.len() > 1 {
            self.deprecated_throw(method)?;
        }
        self.normalize_throw(args)
    }
    pub fn deprecated_throw(&mut self, method: &str) -> Py {
        self.warn("DeprecationWarning",&format!("the (type, exc, tb) signature of {method}() is deprecated, use the single-arg signature instead."),2)
    }
    pub fn normalize_throw(&mut self, args: &[V]) -> Py {
        let cls = &args[0];
        let value = args.get(1).filter(|v| !v.is_none());
        let traceback = args.get(2).filter(|v| !v.is_none());
        if let Some(v) = traceback
            && v.type_name() != "traceback"
        {
            return Err(ty("throw() third argument must be a traceback object"));
        }
        let ex = if cls.fault().is_some() {
            if value.is_some() {
                return Err(ty("instance exception may not have a separate value"));
            }
            cls.clone()
        } else {
            if cls.class_name().is_none() || !self.subtype(cls, &self.classes["BaseException"]) {
                return Err(ty(format!(
                    "exceptions must be classes or instances deriving from BaseException, not {}",
                    cls.type_name()
                )));
            }
            match value {
                Some(v) if v.fault().is_some() && self.isinstance(v, cls)? => v.clone(),
                Some(v) if matches!(v.obj(), Some(Obj::Tuple(_))) => {
                    let Some(Obj::Tuple(t)) = v.obj() else {
                        unreachable!()
                    };
                    self.exception_instance(cls, t).unwrap_or_else(|e| e)
                }
                Some(v) => self
                    .exception_instance(cls, std::slice::from_ref(v))
                    .unwrap_or_else(|e| e),
                None => self.exception_instance(cls, &[]).unwrap_or_else(|e| e),
            }
        };
        if let Some(tb) = traceback {
            self.set_exception_attr(&ex, "__traceback__", tb)?;
        }
        Ok(ex)
    }
    pub fn matches_error(&mut self, ex: &V, cls: &V) -> Py<bool> {
        if ex.is_unsupported() {
            return Ok(false);
        }
        if let Some(Obj::Tuple(classes)) = cls.storage().obj() {
            let base = &self.classes["BaseException"];
            if classes
                .iter()
                .any(|c| c.class_name().is_none() || !self.subtype(c, base))
            {
                return Err(ty(
                    "catching classes that do not inherit from BaseException is not allowed",
                ));
            }
            for c in classes {
                if self.isinstance(ex, c)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        if cls.class_name().is_none() || !self.subtype(cls, &self.builtin("BaseException")?) {
            return Err(ty(
                "catching classes that do not inherit from BaseException is not allowed",
            ));
        }
        self.isinstance(ex, cls)
    }
    pub fn display_error(&mut self, e: &V, seen: &mut HashSet<u64>) {
        let Some(f) = e.fault() else { return };
        if !seen.insert(e.id()) {
            return;
        }
        let cause = f.cause.borrow().clone();
        let ctx = f.context.borrow().clone();
        if !cause.is_none() && !seen.contains(&cause.id()) {
            self.display_error(&cause, seen);
            eprintln!("\nThe above exception was the direct cause of the following exception:\n");
        } else if !f.suppress.get() && !ctx.is_none() && !seen.contains(&ctx.id()) {
            self.display_error(&ctx, seen);
            eprintln!("\nDuring handling of the above exception, another exception occurred:\n");
        }
        if !f.trace.borrow().is_empty() {
            eprintln!("Traceback (most recent call last):");
            for site in f.trace.borrow().iter().rev() {
                eprintln!(
                    "  File {:?}, line {}, in {}",
                    site.file, site.line, site.name
                );
            }
        }
        let msg = self
            .string(e)
            .unwrap_or_else(|_| "<exception str() failed>".into());
        if msg.is_empty() {
            eprintln!("{}", f.name)
        } else {
            eprintln!("{}: {msg}", f.name)
        }
        if let Some(notes) = f.fields().attr("__notes__")
            && let Ok(items) = self.collect_iter(&notes)
        {
            for note in items {
                eprintln!(
                    "{}",
                    self.string(&note)
                        .unwrap_or_else(|_| "<note str() failed>".into())
                )
            }
        }
    }
}
