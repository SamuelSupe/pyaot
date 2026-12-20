//! Expat never calls into the user program. Copy event arguments while the
//! C buffers live, then dispatch after returning from XML_Parse. Handlers
//! can change each other without aliasing the parser or the event queue.
use super::*;

pub(super) struct Sink {
    pub parser: Ptr,
    pub events: Vec<V>,
    pub error: Option<V>,
    pub depth_limit: usize,
}
impl Sink {
    fn add(&mut self, key: &str, args: Vec<V>) {
        let mut record = vec![V::str(key), V::tuple(args)];
        record.extend(position(self.parser));
        self.events.push(V::tuple(record));
    }
}
fn number(x: i32) -> V {
    V::int(x as i64)
}

// SAFETY: only registered with install, which is given a live, exclusively
// borrowed Sink by parse for the duration of the synchronous native call.
unsafe fn sink<'a>(p: Ptr) -> &'a mut Sink {
    unsafe { &mut *p.cast::<Sink>() }
}

unsafe extern "C" fn start(p: Ptr, name: Str, attributes: *const Str) {
    // SAFETY: Expat supplies a NULL-terminated array of key/value pointers.
    unsafe {
        let s = sink(p);
        let mut pairs = Vec::new();
        let mut a = attributes;
        while !(*a).is_null() {
            pairs.push(string(*a));
            pairs.push(string(*a.add(1)));
            a = a.add(2);
        }
        let count = XML_GetSpecifiedAttributeCount(s.parser);
        s.add(
            "StartElementHandler",
            vec![string(name), V::list(pairs), number(count)],
        );
    }
}

macro_rules! event{
    ($name:ident,$kind:literal,($($arg:ident:$ty:ty),*)=>[$($value:expr),*])=>{
        unsafe extern "C" fn $name(p:Ptr,$($arg:$ty),*){
            // SAFETY: arguments are valid, nullable strings or counted
            // buffers per the callback signatures in expat.h.
            unsafe{sink(p).add($kind,vec![$($value),*]);}
        }
    };
}
event!(end,"EndElementHandler",(name:Str)=>[string(name)]);
event!(text,"CharacterDataHandler",(s:Str,len:i32)=>[counted(s,len)]);
event!(default,"DefaultHandler",(s:Str,len:i32)=>[counted(s,len)]);
event!(ns,"StartNamespaceDeclHandler",(prefix:Str,uri:Str)=>[string(prefix),string(uri)]);
event!(ns_end,"EndNamespaceDeclHandler",(prefix:Str)=>[string(prefix)]);
event!(comment,"CommentHandler",(s:Str)=>[string(s)]);
event!(pi,"ProcessingInstructionHandler",(key:Str,value:Str)=>[string(key),string(value)]);
event!(cdata,"StartCdataSectionHandler",()=>[]);
event!(cdata_end,"EndCdataSectionHandler",()=>[]);
event!(doc,"StartDoctypeDeclHandler",(name:Str,sys:Str,public:Str,internal:i32)=>[string(name),string(sys),string(public),number(internal)]);
event!(doc_end,"EndDoctypeDeclHandler",()=>[]);
event!(decl,"XmlDeclHandler",(version:Str,enc:Str,standalone:i32)=>[string(version),string(enc),number(standalone)]);
event!(skipped,"SkippedEntityHandler",(name:Str,parameter:i32)=>[string(name),number(parameter)]);
event!(notation,"NotationDeclHandler",(name:Str,base:Str,sys:Str,public:Str)=>[string(name),string(base),string(sys),string(public)]);
event!(attlist,"AttlistDeclHandler",(name:Str,key:Str,kind:Str,val:Str,required:i32)=>[string(name),string(key),string(kind),string(val),number(required)]);
event!(entity,"EntityDeclHandler",(name:Str,is_param:i32,val:Str,len:i32,base:Str,sys:Str,public:Str,notation:Str)=>[string(name),number(is_param),counted(val,len),string(base),string(sys),string(public),string(notation)]);

unsafe extern "C" fn not_standalone(p: Ptr) -> i32 {
    // SAFETY: the callback runs synchronously with its live user data.
    unsafe {
        sink(p).add("NotStandaloneHandler", vec![]);
    }
    1
}

unsafe extern "C" fn external(p: Ptr, context: Str, base: Str, system: Str, public: Str) -> i32 {
    // SAFETY: XML_SetExternalEntityRefHandlerArg supplies the sink as arg 1.
    unsafe {
        sink(p).add(
            "ExternalEntityRefHandler",
            vec![
                string(context),
                string(base),
                string(system),
                string(public),
            ],
        );
    }
    // No external document is ever opened by the native parser.
    1
}

fn content(root: &Model, limit: usize) -> Py {
    // Explicit postorder traversal also handles deeply nested DTD models.
    let mut stack = vec![(root, false, 0)];
    let mut result = Vec::new();
    while let Some((node, done, depth)) = stack.pop() {
        if depth >= limit {
            return Err(err(
                "RecursionError",
                "maximum recursion depth exceeded while building a content model",
            ));
        }
        let n = node.count as usize;
        if !done && n != 0 {
            stack.push((node, true, depth));
            // SAFETY: Expat defines children as an array of count elements
            // owned by the root until XML_FreeContentModel is called.
            let children = unsafe { std::slice::from_raw_parts(node.children, n) };
            stack.extend(children.iter().rev().map(|child| (child, false, depth + 1)));
        } else {
            let items = result.split_off(result.len() - n);
            let name = unsafe { string(node.name) };
            result.push(V::tuple(vec![
                number(node.kind),
                number(node.quant),
                name,
                V::tuple(items),
            ]));
        }
    }
    Ok(result.pop().unwrap())
}
unsafe extern "C" fn element_decl(p: Ptr, name: Str, model: *mut Model) {
    // SAFETY: the handler owns this entire model and must release it once.
    unsafe {
        let s = sink(p);
        if model.is_null() {
            s.error = Some(err("MemoryError", "XML content model"));
            return;
        }
        let value = content(&*model, s.depth_limit);
        XML_FreeContentModel(s.parser, model);
        match value {
            Ok(value) => s.add("ElementDeclHandler", vec![string(name), value]),
            Err(e) => s.error = Some(e),
        }
    }
}
// Expat resolves encodings while a declaration is parsed, which can span
// feeds. Supply a stateless one-byte map without calling user codec hooks.
fn encoding_map(name: &str) -> Py<[i32; 256]> {
    let invalid = || value_error("multi-byte encodings are not supported");
    if name.eq_ignore_ascii_case("undefined") {
        return Err(err(
            "UnicodeError",
            "decoding with 'undefined' codec failed",
        ));
    }
    let canonical = codec::canonical(name)?;
    if !matches!(canonical, "ascii" | "latin-1")
        && pyaot_unicode::legacy::single(canonical).is_none()
    {
        return Err(invalid());
    }
    let bytes = std::array::from_fn::<u8, 256, _>(|i| i as u8);
    let decoded = codec::decode(&bytes, canonical, "replace")?;
    let mut map = [-1; 256];
    for (slot, c) in map.iter_mut().zip(decoded.chars()) {
        if c != '\u{fffd}' {
            *slot = c as i32;
        }
    }
    Ok(map)
}

unsafe extern "C" fn unknown_encoding(p: Ptr, name: Str, info: *mut Encoding) -> i32 {
    // SAFETY: Expat owns both the NUL-terminated encoding name and the
    // writable output record. No callbacks or auxiliary allocations escape.
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy();
    match encoding_map(&name) {
        Ok(map) => {
            unsafe {
                info.write(Encoding {
                    map,
                    data: ptr::null_mut(),
                    convert: None,
                    release: None,
                });
            }
            1
        }
        Err(e) => {
            unsafe {
                sink(p).error = Some(e);
            }
            0
        }
    }
}
pub(super) unsafe fn install(parser: Ptr, ctx: Ptr, flags: i64) {
    // SAFETY: ctx points to the active sink. The caller clears it before
    // dropping that sink. These callbacks match the narrow Expat C ABI.
    // A default handler must see raw markup for events whose specific
    // handler is absent. The bit order is shared with pyexpat._markup.
    let enabled = |index: u32| flags & 12 == 0 || flags & (1i64 << index) != 0;
    unsafe {
        XML_SetUserData(parser, ctx);
        XML_SetUnknownEncodingHandler(parser, Some(unknown_encoding), ctx);
        XML_SetElementHandler(
            parser,
            if enabled(6) { Some(start) } else { None },
            if enabled(7) { Some(end) } else { None },
        );
        XML_SetCharacterDataHandler(parser, if enabled(8) { Some(text) } else { None });
        XML_SetNamespaceDeclHandler(
            parser,
            if enabled(9) { Some(ns) } else { None },
            if enabled(10) { Some(ns_end) } else { None },
        );
        XML_SetCommentHandler(parser, if enabled(11) { Some(comment) } else { None });
        XML_SetProcessingInstructionHandler(parser, if enabled(12) { Some(pi) } else { None });
        XML_SetCdataSectionHandler(
            parser,
            if enabled(13) { Some(cdata) } else { None },
            if enabled(14) { Some(cdata_end) } else { None },
        );
        XML_SetDoctypeDeclHandler(
            parser,
            if enabled(15) { Some(doc) } else { None },
            if enabled(16) { Some(doc_end) } else { None },
        );
        XML_SetXmlDeclHandler(parser, if enabled(17) { Some(decl) } else { None });
        XML_SetSkippedEntityHandler(parser, if flags & 16 != 0 { Some(skipped) } else { None });
        XML_SetNotationDeclHandler(parser, if enabled(18) { Some(notation) } else { None });
        XML_SetAttlistDeclHandler(parser, if enabled(19) { Some(attlist) } else { None });
        XML_SetEntityDeclHandler(parser, if enabled(20) { Some(entity) } else { None });
        XML_SetElementDeclHandler(
            parser,
            if enabled(21) {
                Some(element_decl)
            } else {
                None
            },
        );
        XML_SetNotStandaloneHandler(
            parser,
            if flags & 32 != 0 {
                Some(not_standalone)
            } else {
                None
            },
        );
        XML_SetExternalEntityRefHandlerArg(parser, ctx);
        XML_SetExternalEntityRefHandler(parser, if flags & 2 != 0 { Some(external) } else { None });
        if flags & 4 != 0 {
            XML_SetDefaultHandler(parser, default)
        } else {
            XML_SetDefaultHandlerExpand(parser, if flags & 8 != 0 { Some(default) } else { None })
        }
    }
}
