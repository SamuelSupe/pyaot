//! Ownership boundary for the bundled, independent Expat library.
use super::*;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::{self, NonNull};
mod ffi;
use ffi::*;
mod events;

type Ptr = *mut c_void;
type Str = *const c_char;

// Expat child parsers borrow their parent's internal tables. Keep those
// tables alive even after the Python wrapper and its handlers are gone.
pub struct Parser(std::rc::Rc<State>);
struct State {
    handle: NonNull<c_void>,
    _parent: Option<std::rc::Rc<State>>,
}
impl Drop for State {
    fn drop(&mut self) {
        // SAFETY: the pointer is acquired by create and never moved out of
        // this reference-counted Python object.
        unsafe { XML_ParserFree(self.handle.as_ptr()) }
    }
}

fn cstr(v: &V) -> Py<Option<CString>> {
    if v.is_none() {
        return Ok(None);
    }
    CString::new(codec::encode(v.as_str()?, "utf-8", "strict")?)
        .map(Some)
        .map_err(|_| value_error("embedded null character"))
}
fn raw(s: &Option<CString>) -> Str {
    s.as_ref().map_or(ptr::null(), |x| x.as_ptr())
}
unsafe fn counted(p: Str, n: i32) -> V {
    if p.is_null() {
        return V::NONE;
    }
    // SAFETY: callbacks supply a valid n-byte slice of UTF-8.
    let bytes = unsafe { std::slice::from_raw_parts(p.cast(), n as usize) };
    V::str(pytext::from_str(&String::from_utf8_lossy(bytes)))
}
unsafe fn string(p: Str) -> V {
    if p.is_null() {
        return V::NONE;
    }
    // SAFETY: Expat's nullable names are terminated by NUL.
    V::str(pytext::from_str(
        &unsafe { CStr::from_ptr(p) }.to_string_lossy(),
    ))
}
fn create(enc: &V, sep: &V) -> Py {
    let name = cstr(enc)?;
    let handle = if sep.is_none() {
        // SAFETY: Expat copies the optional encoding before returning.
        unsafe { XML_ParserCreate(raw(&name)) }
    } else {
        let text = sep.as_str()?;
        if text.len() > 1 {
            return Err(value_error(
                "namespace_separator must be at most one character",
            ));
        }
        let byte = text.as_bytes().first().copied().unwrap_or(0);
        unsafe { XML_ParserCreateNS(raw(&name), byte as c_char) }
    };
    let handle = NonNull::new(handle).ok_or_else(|| err("MemoryError", "XML parser"))?;
    Ok(V::new(Obj::Xml(Parser(std::rc::Rc::new(State {
        handle,
        _parent: None,
    })))))
}
fn position(handle: Ptr) -> [V; 3] {
    // SAFETY: only called with live parser pointers.
    unsafe {
        [
            V::int(XML_GetCurrentLineNumber64(handle) as i64),
            V::int(XML_GetCurrentColumnNumber64(handle) as i64),
            V::int(XML_GetCurrentByteIndex64(handle)),
        ]
    }
}
fn parse(handle: Ptr, args: &[V], depth_limit: usize) -> Py {
    let text = args[1].text();
    let bytes = if let Some(text) = text {
        codec::encode(text, "utf-8", "strict")?
    } else {
        methods::binary::bytes_data(&args[1])?
    };
    let count = i32::try_from(bytes.len()).map_err(|_| overflow("XML input too large"))?;
    let done = i32::from(args[2].as_i64()? != 0);
    let flags = args[3].as_i64()?;
    let mut sink = events::Sink {
        parser: handle,
        events: vec![],
        error: None,
        depth_limit,
    };
    // SAFETY: no user code runs during XML_Parse, only our synchronous
    // callbacks. Clear all callback data pointers before moving the sink.
    let error = unsafe {
        if text.is_some() {
            XML_SetEncoding(handle, c"UTF-8".as_ptr());
        }
        XML_SetReturnNSTriplet(handle, (flags & 1) as i32);
        events::install(handle, ptr::from_mut(&mut sink).cast(), flags);
        let status = XML_Parse(handle, bytes.as_ptr().cast(), count, done);
        XML_SetUserData(handle, ptr::null_mut());
        XML_SetUnknownEncodingHandler(handle, None, ptr::null_mut());
        XML_SetExternalEntityRefHandlerArg(handle, ptr::null_mut());
        if status == 0 {
            XML_GetErrorCode(handle)
        } else {
            0
        }
    };
    if let Some(e) = sink.error {
        return Err(e);
    }
    let mut fields = vec![V::list(sink.events), V::int(error.into())];
    fields.extend(position(handle));
    Ok(V::tuple(fields))
}

pub fn call(vm: &Vm, n: &str, args: &[V], kw: &Kw) -> Py {
    no_kw(n, kw)?;
    let size = match n {
        "parse" => 4,
        "child" => 3,
        "error" => 1,
        _ => 2,
    };
    arity(n, args, size, size)?;
    if n == "create" {
        return create(&args[0], &args[1]);
    }
    if n == "error" {
        let code =
            i32::try_from(args[0].as_i64()?).map_err(|_| overflow("error code out of range"))?;
        // SAFETY: error strings are static or null.
        return Ok(unsafe { string(XML_ErrorString(code)) });
    }
    let Some(Obj::Xml(parser)) = args[0].obj() else {
        return Err(ty("expected an XML parser"));
    };
    let handle = parser.0.handle.as_ptr();
    // SAFETY: the argument owns the parser for the entire call. No borrowed
    // pointers are stored in the settings.
    match n {
        "parse" => parse(
            handle,
            args,
            vm.recursion_limit.saturating_sub(vm.stack.len()),
        ),
        "child" => {
            let context = cstr(&args[1])?;
            let encoding = cstr(&args[2])?;
            // SAFETY: the inputs remain valid during this synchronous call.
            // No external resource is opened. Caller supplies all child bytes.
            let ptr =
                unsafe { XML_ExternalEntityParserCreate(handle, raw(&context), raw(&encoding)) };
            let handle = NonNull::new(ptr)
                .ok_or_else(|| err("MemoryError", "cannot create external entity parser"))?;
            Ok(V::new(Obj::Xml(Parser(std::rc::Rc::new(State {
                handle,
                _parent: Some(parser.0.clone()),
            })))))
        }
        "foreign" => Ok(V::int(
            unsafe { XML_UseForeignDTD(handle, u8::from(args[1].as_i64()? != 0)) }.into(),
        )),
        "entity_limit" | "alloc_limit" => {
            let threshold = args[1].integer().ok_or_else(|| ty("expected integer"))?;
            if threshold.is_negative() {
                return Err(value_error("threshold must be non-negative"));
            }
            let threshold = threshold
                .to_u64()
                .ok_or_else(|| overflow("threshold does not fit an unsigned long long"))?;
            let success = unsafe {
                if n == "entity_limit" {
                    XML_SetBillionLaughsAttackProtectionActivationThreshold(handle, threshold)
                } else {
                    XML_SetAllocTrackerActivationThreshold(handle, threshold)
                }
            };
            Ok(V::bool(success != 0))
        }
        "entity_factor" | "alloc_factor" => {
            let factor = args[1].as_f64()? as f32;
            let success = unsafe {
                if n == "entity_factor" {
                    XML_SetBillionLaughsAttackProtectionMaximumAmplification(handle, factor)
                } else {
                    XML_SetAllocTrackerMaximumAmplification(handle, factor)
                }
            };
            Ok(V::bool(success != 0))
        }
        "base" => {
            let name = cstr(&args[1])?;
            if unsafe { XML_SetBase(handle, raw(&name)) } == 0 {
                return Err(err("MemoryError", "XML base"));
            }
            ok()
        }
        "defer" => Ok(V::bool(
            unsafe { XML_SetReparseDeferralEnabled(handle, u8::from(args[1].as_i64()? != 0)) } != 0,
        )),
        "param" => {
            let value = args[1].as_i64()?;
            if !(0..=2).contains(&value) {
                return Err(value_error("invalid XML parameter entity mode"));
            }
            Ok(V::int(
                unsafe { XML_SetParamEntityParsing(handle, value as i32) }.into(),
            ))
        }
        _ => Err(unsupported(format!("unknown XML operation {n}"))),
    }
}
