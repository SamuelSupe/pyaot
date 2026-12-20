//! The only interface callable by generated machine code. An incoming slot
//! pointer is borrowed for one call; a successful return transfers one count.
#![allow(non_snake_case)]
use super::*;
use std::io::Write;
use std::{
    ffi::{CStr, c_char},
    slice,
};
use tracing::monitoring as mon;
mod stack;

#[unsafe(no_mangle)]
extern "C" fn pyaot_store(slot: &mut V, value: V) {
    *slot = value
}
#[unsafe(no_mangle)]
extern "C" fn pyaot_take(slot: &mut V) -> V {
    std::mem::take(slot)
}
#[unsafe(no_mangle)]
extern "C" fn pyaot_suspend(frame: &mut Frame, pc: u32) {
    frame.pc = pc
}

#[unsafe(export_name = pyaot_abi::start_symbol!())]
unsafe extern "C" fn pyaot_start(
    argc: i32,
    argv: *const *const c_char,
    bytes: *const u8,
    len: u64,
    entries: *const Native,
    entry_count: u64,
) -> i32 {
    // SAFETY: only main generated in llvm.rs calls this symbol. argv is the
    // process argument array; the two other arrays are compiler constants.
    // SAFETY: this entry owns process startup. Python writes to a closed pipe
    // must raise BrokenPipeError instead of terminating via SIGPIPE.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
        // Let writes that exceed RLIMIT_FSIZE propagate EFBIG to the caller.
        libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
        // Initialize text encoding from the environment. Numeric formatting
        // remains in C until locale.setlocale() selects another category.
        libc::setlocale(libc::LC_CTYPE, c"".as_ptr());
    }
    let args = unsafe { slice::from_raw_parts(argv, argc as usize) }
        .iter()
        .map(|&s| codec::os_decode(unsafe { CStr::from_ptr(s) }.to_bytes()))
        .collect::<Vec<_>>();
    // SAFETY: generated main passes an immutable constant in .pyaot.meta.
    // This section remains mapped until process exit, including in workers.
    let section: &'static [u8] = unsafe { slice::from_raw_parts(bytes, len as usize) };
    let Ok(program) = abi::Program::index_metadata(section) else {
        eprintln!("pyaot: invalid native metadata");
        return 70;
    };
    // The table length comes from native code independently of the data
    // section. Never construct a slice using an unchecked metadata count.
    if program.abi != abi::VERSION || program.functions.len() as u64 != entry_count {
        return 70;
    }
    let table = unsafe { slice::from_raw_parts(entries, program.functions.len()) }.to_vec();
    let run = stack::run(move |floor| {
        signals::start_main();
        gc::configure();
        let status = Vm::new(core::metadata::load(program), table, args, floor).run();
        gc::collect();
        gc::report();
        let _ = std::io::stdout().flush();
        let _ = std::io::stderr().flush();
        status
    });
    match run {
        Ok(status) => status,
        Err(e) => {
            eprintln!("pyaot: could not allocate native stack: {e}");
            70
        }
    }
}

struct Site<'a> {
    cx: &'a mut Vm,
    fr: &'a mut Frame,
    k: u32,
}
macro_rules! operand {
    (receiver) => {
        &mut V
    };
    ($arg:ident) => {
        &V
    };
}
macro_rules! exports{
    ($( $name:ident ( $( $arg:ident ),* ) ),*)=>{
        $(
            #[unsafe(export_name=concat!("pyaot_",stringify!($name)))]
            extern "C" fn $name(cx:&mut Vm,fr:&mut Frame,k:u32,position:u32,$($arg:operand!($arg)),*)->V{
                if stringify!($name)=="TraceLine"{
                    if k>=2{
                        if cx.tracing.monitors(mon::JUMP)&&let Err(e)=cx.monitor_event(mon::JUMP,&[V::int(2*i64::from(k-2))]){
                            return cx.record(fr,e,"Trace")
                        }
                        return V::NONE
                    }
                    let previous=fr.last_statement;
                    if k==0{fr.last_statement=position;}
                    if !cx.tracing.lines()&&!cx.tracing.monitors(mon::LINE)&&!signals::pending(){return V::NONE}
                    if cx.tracing.monitors(mon::LINE)&&previous!=0&&fr.last_line.is_none(){
                        fr.last_line=Some((cx.program.functions[fr.code as usize].positions[previous as usize][0],previous));
                    }
                }
                gc::check(cx);
                fr.position=position;
                if allocations::enabled(){allocations::position(position)}
                if cx.signals.dumps.active{
                    let code=&cx.program.functions[fr.code as usize];
                    signals::dump::site(cx.stack.len(),fr.code,code.positions.get(position as usize).map_or(code.line,|p|p[0]));
                }
                if let Some(active)=cx.stack.last_mut(){active.position=position;}
                if stringify!($name)!="TraceLine"&&cx.tracing.monitors(mon::INSTRUCTION)
                    &&let Err(e)=cx.monitor_event(mon::INSTRUCTION,&[]){return cx.record(fr,e,"Trace")}
                if stringify!($name)!="TraceLine"&&cx.tracing.lines()
                    &&let Err(e)=cx.trace_opcode(){return cx.record(fr,e,"Trace")}
                match (Site{cx,fr,k}).$name($($arg),*){
                    Ok(v)=>v,
                    Err(e)=>cx.record(fr,e,stringify!($name))
                }
            }
        )*
    }
}
pyaot_abi::native_ops!(exports);

impl Site<'_> {
    fn name(&self) -> &'static str {
        // The native image owns the decoded UTF-8 slice for the process lifetime.
        self.cx.program.names[self.k as usize]
    }
    fn TraceLine(self) -> Py {
        self.cx.check_signals()?;
        if self.cx.tracing.lines() || self.cx.tracing.monitors(mon::LINE) {
            self.cx.trace_line(self.fr)
        } else {
            ok()
        }
    }
    fn Copy(self, a: &V) -> Py {
        Ok(a.clone())
    }
    fn Constant(self) -> Py {
        Ok(self.cx.constant(self.k as usize).clone())
    }
    fn Load(self) -> Py {
        if !self.fr.outer_iter.is_none() && self.name() == ".0" {
            return Ok(std::mem::take(&mut self.fr.outer_iter));
        }
        self.cx.load(self.fr, self.name())
    }
    fn Store(self, a: &V) -> Py {
        self.cx.store(self.fr, self.name(), a, false)
    }
    fn OuterStore(self, a: &V) -> Py {
        self.cx.store(self.fr, self.name(), a, true)
    }
    fn Delete(self) -> Py {
        self.cx.unbind(self.fr, self.name(), true)
    }
    fn Unbind(self) -> Py {
        self.cx.unbind(self.fr, self.name(), false)
    }
    fn GetAttr(self, a: &V) -> Py {
        self.cx.get_attr(a, self.name())
    }
    fn GetMethod(self, a: &V, receiver: &mut V) -> Py {
        debug_assert!(receiver.is_none());
        self.cx.attribute_for_call(a, self.name(), Some(receiver))
    }
    fn Special(self, a: &V) -> Py {
        let name = self.name();
        self.cx.special(a, name)?.ok_or_else(|| {
            let (protocol, other, keyword, enter, exit) = if name.starts_with("__a") {
                (
                    "asynchronous context manager",
                    "context manager",
                    "with",
                    "__enter__",
                    "__exit__",
                )
            } else {
                (
                    "context manager",
                    "asynchronous context manager",
                    "async with",
                    "__aenter__",
                    "__aexit__",
                )
            };
            let mut message = format!(
                "'{}' object does not support the {protocol} protocol (missed {name} method)",
                a.type_name()
            );
            if self.cx.has_special_descriptor(a, enter) && self.cx.has_special_descriptor(a, exit) {
                message.push_str(&format!(
                    " but it supports the {other} protocol. Did you mean to use '{keyword}'?"
                ));
            }
            ty(message)
        })
    }
    fn SetAttr(self, a: &V, b: &V) -> Py {
        self.cx.set_attr(a, self.name(), b)
    }
    fn DelAttr(self, a: &V) -> Py {
        self.cx.del_attr(a, self.name())
    }
    fn GetItem(self, a: &V, b: &V) -> Py {
        self.cx.get_item(a, b)
    }
    fn SetItem(self, a: &V, b: &V, c: &V) -> Py {
        self.cx.set_item(a, b, c)
    }
    fn DelItem(self, a: &V, b: &V) -> Py {
        self.cx.del_item(a, b)
    }
    fn Slice(self, a: &V, b: &V, c: &V) -> Py {
        Ok(V::new(Obj::Slice(a.clone(), b.clone(), c.clone())))
    }
    fn Unary(self, a: &V) -> Py {
        self.cx.unary(self.name(), a)
    }
    fn Binary(self, a: &V, b: &V) -> Py {
        self.cx.binary(self.name(), a, b)
    }
    fn Inplace(self, a: &V, b: &V) -> Py {
        self.cx.inplace(self.name(), a, b)
    }
    fn Compare(self, a: &V, b: &V) -> Py {
        self.cx.compare(self.name(), a, b)
    }
    fn Truth(self, a: &V) -> Py {
        let value = self.cx.truth(a)?;
        self.cx.monitor_branch(self.k, value)?;
        Ok(V::bool(value))
    }
    fn List(self) -> Py {
        Ok(V::list(vec![]))
    }
    fn ListFromTuple(self, a: &V) -> Py {
        let Some(Obj::Tuple(items)) = a.obj() else {
            return Err(ty("expected constant tuple"));
        };
        Ok(V::list(items.to_vec()))
    }
    fn DictFromPairs(self, a: &V) -> Py {
        let Some(Obj::Tuple(items)) = a.obj() else {
            return Err(ty("expected constant pairs"));
        };
        let result = V::dict();
        for pair in items.as_chunks::<2>().0 {
            self.cx.put_item(&result, &pair[0], &pair[1])?;
        }
        Ok(result)
    }
    fn Append(self, a: &V, b: &V) -> Py {
        a.as_list()?.borrow_mut().push(b.clone());
        ok()
    }
    fn Extend(self, a: &V, b: &V) -> Py {
        self.cx.extend(a, b).map_err(|error| {
            if error.is_err("TypeError")
                && self.cx.type_of(b).is_ok_and(|cls| {
                    self.cx.class_lookup(&cls, "__iter__").is_none()
                        && self.cx.class_lookup(&cls, "__getitem__").is_none()
                })
            {
                ty(format!(
                    "Value after * must be an iterable, not {}",
                    b.type_name()
                ))
            } else {
                error
            }
        })
    }
    fn Tuple(self, a: &V) -> Py {
        Ok(V::tuple(a.as_list()?.borrow().clone()))
    }
    fn Dict(self) -> Py {
        Ok(V::dict())
    }
    fn Put(self, a: &V, b: &V, c: &V) -> Py {
        self.cx.put_item(a, b, c)
    }
    fn Update(self, a: &V, b: &V) -> Py {
        self.cx.merge_entries(a, b, false, true)
    }
    fn Set(self, a: &V) -> Py {
        let v = V::set(false);
        self.cx.update(&v, a, false)?;
        Ok(v)
    }
    fn AddSet(self, a: &V, b: &V) -> Py {
        self.cx.put_item(a, b, &V::NONE)
    }
    fn Unpack(self, a: &V) -> Py {
        self.cx.unpack(a, self.k)
    }
    fn ItemAt(self, a: &V) -> Py {
        self.cx.get_item(a, &V::int(self.k as i64))
    }
    fn Format(self, a: &V, b: &V) -> Py {
        self.cx.format(a, self.k as u8, b.as_str()?).map(V::str)
    }
    fn Join(self, a: &V) -> Py {
        let mut out = String::new();
        for item in a.as_list()?.borrow().iter() {
            out.push_str(item.as_str()?);
        }
        Ok(V::str(out))
    }
    fn Iter(self, a: &V) -> Py {
        if self.k == 1 && matches!(a.obj(),Some(Obj::Generator(g)) if g.coroutine) {
            let code = self.cx.get_attr(&self.fr.fun, "__code__")?;
            if code
                .attrs()
                .and_then(|d| d.attr("co_flags"))
                .is_some_and(|v| v.as_i64().is_ok_and(|flags| flags & 256 != 0))
            {
                return Ok(a.clone());
            }
            return Err(ty(
                "cannot 'yield from' a coroutine object in a non-coroutine generator",
            ));
        }
        self.cx.iter(a)
    }
    fn Next(self, a: &V) -> Py {
        // A generator filter can loop back here without yielding or
        // crossing a line boundary. Poll before advancing the iterator.
        if signals::pending() {
            self.cx.check_signals()?;
        }
        let item = self.cx.next(a)?;
        self.cx.monitor_branch(self.k, item.is_some())?;
        Ok(item.unwrap_or(V::END))
    }
    fn Call(self, a: &V, b: &V, c: &V) -> Py {
        let args = b.as_list()?.borrow().clone();
        // Collect every **mapping before validating string keys. A native
        // constructor can report field conflicts before ordinary binding.
        let keywords = match c.kw() {
            Ok(kw) => kw,
            Err(error) => return self.cx.invalid_call_keywords(a, b, c, error),
        };
        gc::with_arguments(b, c, || {
            self.cx.monitored_call(a, &args, &keywords, self.k != 0)
        })
    }
    fn Call0(self, a: &V) -> Py {
        self.cx.monitored_call(a, &[], &Kw::new(), false)
    }
    fn Call1(self, a: &V, b: &V) -> Py {
        self.cx
            .monitored_call(a, std::slice::from_ref(b), &Kw::new(), false)
    }
    fn Call2(self, a: &V, b: &V, c: &V) -> Py {
        self.cx
            .monitored_call(a, &[b.clone(), c.clone()], &Kw::new(), false)
    }
    fn Method0(self, a: &V, b: &V) -> Py {
        if b.is_none() {
            self.Call0(a)
        } else {
            self.Call1(a, b)
        }
    }
    fn Method1(self, a: &V, b: &V, c: &V) -> Py {
        if b.is_none() {
            self.Call1(a, c)
        } else {
            self.Call2(a, b, c)
        }
    }
    fn Method2(self, a: &V, b: &V, c: &V, d: &V) -> Py {
        if b.is_none() {
            self.Call2(a, c, d)
        } else {
            self.cx
                .monitored_call(a, &[b.clone(), c.clone(), d.clone()], &Kw::new(), false)
        }
    }
    fn Keyword(self, a: &V, b: &V) -> Py {
        let name = self.name();
        if a.attr(name).is_some() {
            return Err(ty(format!(
                "got multiple values for keyword argument '{name}'"
            )));
        }
        a.put(name, b.clone());
        ok()
    }
    fn Keywords(self, a: &V, b: &V) -> Py {
        self.cx.update(a, b, true)
    }
    fn Function(self, a: &V, b: &V, c: &V) -> Py {
        self.cx
            .function(self.fr, self.k, a.clone(), b.clone(), c, false)
    }
    fn Class(self, a: &V, b: &V, c: &V) -> Py {
        self.cx.build_class(self.fr, self.k, a, b, c)
    }
    fn MakeThunk(self, a: &V) -> Py {
        Ok(V::new(Obj::Deferred(self.cx.function(
            self.fr,
            self.k,
            V::dict(),
            V::dict(),
            a,
            true,
        )?)))
    }
    fn TypeParameter(self, a: &V, b: &V, c: &V) -> Py {
        self.cx.type_parameter(self.k, a, b, c)
    }
    fn TypeAlias(self, a: &V, b: &V) -> Py {
        let name = self.name();
        self.cx.type_alias(self.fr, name, a, b)
    }
    fn Comprehension(self, a: &V, b: &V, c: &V) -> Py {
        let f = self
            .cx
            .function(self.fr, self.k, V::dict(), V::dict(), c, false)?;
        let Some(Obj::Function(info)) = f.obj() else {
            unreachable!()
        };
        self.cx
            .call_with_cursor(&f, info, std::slice::from_ref(a), &Kw::new(), Some(b))
    }
    fn Import(self, a: &V, b: &V, c: &V) -> Py {
        self.cx.import_statement(self.fr, self.k, a, b, c)
    }
    fn ImportFrom(self, a: &V) -> Py {
        self.cx.import_attr(a, self.name())
    }
    fn ImportAll(self, a: &V) -> Py {
        self.cx.import_all(a, self.fr.vars())
    }
    fn TakeError(self) -> Py {
        let pending = std::mem::take(&mut self.fr.pending);
        // A capability failure bypasses every except clause, including bare
        // except and except*. Cleanup landing pads still receive the fault.
        if self.k == 1 && pending.is_unsupported() {
            return Err(pending);
        }
        Ok(pending)
    }
    fn Raise(self, a: &V, b: &V) -> Py {
        let e = self.cx.exception(a)?;
        if self.k != 0 {
            let f = e.fault().unwrap();
            let cause = if b.is_none() {
                V::NONE
            } else if b.fault().is_some()
                || b.class_name().is_some() && self.cx.subtype(b, &self.cx.classes["BaseException"])
            {
                self.cx.exception(b)?
            } else {
                return Err(ty(
                    "exception cause must be None or derive from BaseException",
                ));
            };
            f.cause.replace(cause);
            f.suppress.set(true);
        }
        Err(e)
    }
    fn Reraise(self) -> Py {
        Err(self
            .cx
            .handled
            .last()
            .filter(|x| !x.is_none())
            .cloned()
            .unwrap_or_else(|| err("RuntimeError", "No active exception to reraise")))
    }
    fn Assertion(self, a: &V) -> Py {
        Err(Fault::make(
            "AssertionError",
            V::NONE,
            if self.k == 1 { vec![a.clone()] } else { vec![] },
        ))
    }
    fn PushError(self, a: &V) -> Py {
        if !a.is_none() {
            self.cx
                .monitor_event(mon::HANDLED, std::slice::from_ref(a))?;
        }
        let v = if a.is_none() {
            self.cx.handled.last().cloned().unwrap_or_default()
        } else {
            a.clone()
        };
        self.cx.handled.push(v);
        ok()
    }
    fn PopError(self) -> Py {
        self.cx.handled.pop();
        ok()
    }
    fn EndCleanup(self, original: &V) -> Py {
        self.cx.handled.pop();
        if original.is_unsupported() {
            return Err(original.clone());
        }
        ok()
    }
    fn Matches(self, a: &V, b: &V) -> Py {
        let matched = self.cx.matches_error(a, b)?;
        self.cx.monitor_branch(self.k, matched)?;
        Ok(V::bool(matched))
    }
    fn Restore(self, a: &V) -> Py {
        if self.k == 1 {
            self.cx
                .monitor_event(mon::RERAISE, std::slice::from_ref(a))?;
        }
        Err(a.clone())
    }
    fn Exit(self, a: &V, b: &V) -> Py {
        let ty = if b.is_none() {
            V::NONE
        } else {
            self.cx.type_of(b)?
        };
        let tb = if b.is_none() {
            V::NONE
        } else {
            self.cx.traceback(b)
        };
        self.cx.call(a, &[ty, b.clone(), tb], &Kw::new())
    }
    fn Resume(self) -> Py {
        // An explicit throw or close must reach the suspended yield first.
        let incoming = std::mem::replace(&mut self.fr.incoming, ok())?;
        if signals::pending() {
            self.cx.check_signals()?;
        }
        Ok(incoming)
    }
    fn Delegate(self, a: &V) -> Py {
        self.cx.delegate(self.fr, a)
    }
    fn Delegated(self) -> Py {
        Ok(std::mem::take(&mut self.fr.delegated))
    }
    fn AsyncYield(self, a: &V) -> Py {
        Ok(V::new(Obj::Yielded(a.clone())))
    }
    fn AwaitIter(self, a: &V) -> Py {
        match self.cx.await_iter(a) {
            Err(e) if self.k == 3 && !e.is_unsupported() => {
                let fault = ty(format!(
                    "'async for' received an invalid object from __anext__: {}",
                    a.type_name()
                ));
                let f = fault.fault().unwrap();
                f.cause.replace(e.clone());
                f.context.replace(e);
                f.suppress.set(true);
                Err(fault)
            }
            Err(e)
                if matches!(self.k, 1 | 2)
                    && e.is_err("TypeError")
                    && self.cx.special(a, "__await__")?.is_none() =>
            {
                let method = if self.k == 1 {
                    "__aenter__"
                } else {
                    "__aexit__"
                };
                Err(ty(format!(
                    "'async with' received an object from {method} that does not implement __await__: {}",
                    a.type_name()
                )))
            }
            other => other,
        }
    }
    fn AsyncIter(self, a: &V) -> Py {
        let Some(method) = self.cx.special(a, "__aiter__")? else {
            return Err(ty(format!(
                "'async for' requires an object with __aiter__ method, got {}",
                a.type_name()
            )));
        };
        let it = self.cx.call0(&method)?;
        if self.cx.special(&it, "__anext__")?.is_none() {
            return Err(ty(format!(
                "'async for' received an object from __aiter__ that does not implement __anext__: {}",
                it.type_name()
            )));
        }
        Ok(it)
    }
    fn AsyncNext(self, a: &V) -> Py {
        let method = self
            .cx
            .special(a, "__anext__")?
            .ok_or_else(|| ty("invalid async iterator"))?;
        self.cx.call0(&method)
    }
    fn MatchSequence(self, a: &V) -> Py {
        let before = (self.k & 0xffff) as usize;
        let tail = (self.k >> 16) as usize;
        let n = before + tail.saturating_sub(1);
        if self.cx.pattern_length(a, n, tail != 0)?.is_none() {
            return Ok(V::END);
        }
        self.cx.unpack(a, self.k)
    }
    fn MatchLength(self, a: &V) -> Py {
        let minimum = self.k >> 31 != 0;
        let required = (self.k & 0x7fff_ffff) as usize;
        Ok(self
            .cx
            .pattern_length(a, required, minimum)?
            .map_or(V::END, |n| V::int(n as i64)))
    }
    fn MatchSuffix(self, a: &V, b: &V) -> Py {
        self.cx
            .get_item(a, &V::int(b.as_i64()? - i64::from(self.k)))
    }
    fn MatchMapping(self, a: &V) -> Py {
        if !self.cx.matches_collection(a, true)?
            || self.k != 0 && self.cx.length(a)? < (self.k as usize)
        {
            return Ok(V::END);
        }
        Ok(a.clone())
    }
    fn MatchClass(self, a: &V, b: &V, c: &V) -> Py {
        self.cx.match_class(a, b, c, self.k as usize)
    }
    fn MatchKeys(self, a: &V, b: &V) -> Py {
        self.cx.match_keys(a, &b.as_list()?.borrow())
    }
    fn PatternRest(self, a: &V, b: &V) -> Py {
        let m = V::dict();
        self.cx.update(&m, a, false)?;
        for k in b.as_list()?.borrow().iter() {
            self.cx.remove_item(&m, k)?;
        }
        Ok(m)
    }
    fn SplitGroup(self, a: &V, b: &V) -> Py {
        self.cx.split_group(self.fr, a, b)
    }
    fn MergeGroup(self, a: &V, b: &V) -> Py {
        self.cx.merge_group(a, b)
    }
    fn Annotate(self, a: &V, b: &V) -> Py {
        if self.cx.program.functions[self.fr.code as usize].scope == abi::Scope::Class {
            if matches!(b.obj(), Some(Obj::Deferred(_))) {
                if self.fr.class_annotations.is_none() {
                    self.fr.class_annotations = V::dict();
                }
                self.fr.class_annotations.put(a.as_str()?, b.clone());
                return ok();
            }
            let d = self
                .cx
                .namespace_get(self.fr.vars(), "__annotations__")?
                .ok_or_else(|| err("NameError", "__annotations__"))?;
            return self.cx.set_item(&d, a, b);
        }
        if self.cx.program.functions[self.fr.code as usize].scope == abi::Scope::Module
            && matches!(b.obj(), Some(Obj::Deferred(_)))
        {
            let saved = match self
                .fr
                .vars()
                .attr("__annotate__")
                .as_ref()
                .and_then(V::obj)
            {
                Some(Obj::Bound(_, raw)) if raw.is_dict() => raw.clone(),
                _ => V::dict(),
            };
            saved.put(a.as_str()?, b.clone());
            self.fr
                .vars()
                .put("__annotate__", V::builtin_method("__annotate__", &saved));
            return ok();
        }
        let d = self
            .fr
            .vars()
            .attr("__annotations__")
            .unwrap_or_else(V::dict);
        if !matches!(d.obj(), Some(Obj::Dict(_, false))) {
            return Err(ty("__annotations__ must be a dictionary"));
        }
        d.put(a.as_str()?, b.clone());
        self.fr.vars().put("__annotations__", d);
        ok()
    }
    fn Template(self, a: &V, _: &V) -> Py {
        self.cx.template(a)
    }
    fn Interpolation(self, a: &V, b: &V, c: &V) -> Py {
        let attrs = V::dict();
        attrs.put("value", a.clone());
        attrs.put("expression", c.clone());
        attrs.put("format_spec", b.clone());
        attrs.put(
            "conversion",
            if self.k == 0 {
                V::NONE
            } else {
                V::str((self.k as u8 as char).to_string())
            },
        );
        Ok(V::new(Obj::Record {
            kind: "Interpolation".into(),
            attrs,
        }))
    }
}

// Entry probes are read-only and cannot resolve a lazy binding or run a hook.
// Returning a zero word rejects the candidate before executing any operation.
#[unsafe(no_mangle)]
extern "C" fn pyaot_tracing(cx: &Vm) -> i32 {
    i32::from(cx.tracing.active())
}
#[unsafe(no_mangle)]
extern "C" fn pyaot_scalar_arg(cx: &Vm, fr: &Frame, index: u32) -> u64 {
    let name = &cx.program.functions[fr.code as usize].locals[index as usize];
    fr.vars()
        .attr(name)
        .map(|v| v.id())
        .filter(|v| v & 1 == 1)
        .unwrap_or(0)
}
#[unsafe(no_mangle)]
extern "C" fn pyaot_exact_range(cx: &Vm, fr: &Frame) -> i32 {
    let parent = &fr.env.as_env().parent;
    let Some(Obj::Env(parent)) = parent.obj() else {
        return 0;
    };
    if cx
        .program
        .functions
        .get(parent.code as usize)
        .is_none_or(|c| c.scope != abi::Scope::Module)
    {
        return 0;
    }
    let target = fr
        .globals()
        .attr("range")
        .or_else(|| fr.env.as_env().builtins.attr("range"));
    i32::from(target.is_some_and(|v| v.identical(&cx.classes["range"])))
}
#[unsafe(no_mangle)]
extern "C" fn pyaot_restore_local(cx: &Vm, fr: &Frame, index: u32, value: V) {
    if !value.is_unbound() {
        let name = &cx.program.functions[fr.code as usize].locals[index as usize];
        fr.vars().put(name, value);
    }
}
#[unsafe(no_mangle)]
extern "C" fn pyaot_range_class(cx: &Vm) -> V {
    cx.classes["range"].clone()
}
#[unsafe(no_mangle)]
extern "C" fn pyaot_range_iterator(next: V, stop: V) -> V {
    if let (Some(next), Some(stop)) = (next.integer(), stop.integer()) {
        V::iterator(IteratorState::Range {
            next,
            stop,
            step: BigInt::one(),
        })
    } else {
        V::NONE
    }
}
