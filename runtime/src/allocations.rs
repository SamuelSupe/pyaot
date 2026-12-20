//! Traces of live AOT heap values. Use the same layout accounting as
//! sys.getsizeof. Rust temporaries, tagged integers, and native-library
//! buffers and permanent views of precompiled code are not separate traces.
//! No traced value or frame is retained by the profiler.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Site {
    code: u32,
    position: u32,
}
#[derive(Clone)]
struct Trace {
    bytes: usize,
    frames: Vec<Site>,
    depth: usize,
    sequence: u64,
}
#[derive(Default)]
struct State {
    limit: usize,
    next: u64,
    stack: Vec<Site>,
    live: HashMap<u64, Trace>,
    current: usize,
    peak: usize,
}
thread_local! {
    static ENABLED:Cell<bool>=const{Cell::new(false)};
    static STATIC_METADATA:Cell<bool>=const{Cell::new(false)};
    static DATA:RefCell<State>=RefCell::default();
}
#[inline]
pub fn enabled() -> bool {
    ENABLED.get()
}
pub fn enter(code: u32, position: u32) {
    DATA.with_borrow_mut(|s| s.stack.push(Site { code, position }));
}
pub fn leave() {
    DATA.with_borrow_mut(|s| {
        s.stack.pop();
    });
}
pub fn position(position: u32) {
    DATA.with_borrow_mut(|s| {
        if let Some(top) = s.stack.last_mut() {
            top.position = position
        }
    });
}
// Code objects and their constants already exist in the executable. A
// lazy projection into Python metadata must not charge a one-time copy of
// the whole constant tree to the first caller inspecting a frame.
pub fn code_metadata<T>(init: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            STATIC_METADATA.set(self.0)
        }
    }
    let _scope = Restore(STATIC_METADATA.replace(true));
    init()
}
pub fn allocate(obj: &V) {
    // Environments are private activation records, never Python values.
    if STATIC_METADATA.get() || matches!(obj.obj(), Some(Obj::Env(_))) {
        return;
    }
    let bytes = Vm::native_size_bytes(obj);
    DATA.with_borrow_mut(|s| {
        let frames = s.stack.iter().rev().take(s.limit).copied().collect();
        let depth = s.stack.len();
        let sequence = s.next;
        s.next = s.next.wrapping_add(1);
        s.live.insert(
            obj.id(),
            Trace {
                bytes,
                frames,
                depth,
                sequence,
            },
        );
        s.current += bytes;
        s.peak = s.peak.max(s.current);
    })
}
pub fn release(obj: &Obj) {
    let id = std::ptr::from_ref(obj).addr() as u64;
    let _ = DATA.try_with(|data| {
        let mut s = data.borrow_mut();
        if let Some(t) = s.live.remove(&id) {
            s.current -= t.bytes;
        }
    });
}
fn traceback(vm: &Vm, sites: &[Site]) -> V {
    V::tuple(
        sites
            .iter()
            .map(|site| {
                let code = &vm.program.functions[site.code as usize];
                let line = code
                    .positions
                    .get(site.position as usize)
                    .map_or(code.line, |p| p[0]);
                V::tuple(vec![
                    V::str(vm.base.join(&code.file).to_string_lossy()),
                    V::int(line.into()),
                ])
            })
            .collect(),
    )
}
pub fn call(vm: &mut Vm, name: &str, args: &[V], kw: &Kw) -> Py {
    no_kw(name, kw)?;
    match name {
        "start" => {
            arity(name, args, 0, 1)?;
            let limit = if let Some(n) = args.first() {
                n.as_i64()?
            } else {
                1
            };
            if !(1..=65535).contains(&limit) {
                return Err(value_error(
                    "the number of frames must be in range [1; 65535]",
                ));
            }
            if !enabled() {
                DATA.with_borrow_mut(|s| {
                    s.limit = limit as usize;
                    s.stack = vm
                        .stack
                        .iter()
                        .map(|f| Site {
                            code: f.code,
                            position: f.position,
                        })
                        .collect();
                });
                ENABLED.set(true);
            }
            return ok();
        }
        "_get_object_traceback" => {
            arity(name, args, 1, 1)?;
            let trace = DATA.with_borrow(|s| s.live.get(&args[0].id()).cloned());
            return Ok(trace.map_or(V::NONE, |t| traceback(vm, &t.frames)));
        }
        _ => arity(name, args, 0, 0)?,
    }
    match name {
        "is_tracing" => Ok(V::bool(enabled())),
        "stop" => {
            ENABLED.set(false);
            DATA.set(State::default());
            ok()
        }
        "clear_traces" => {
            DATA.with_borrow_mut(|s| {
                s.live = HashMap::new();
                s.current = 0;
                s.peak = 0;
            });
            ok()
        }
        "reset_peak" => {
            DATA.with_borrow_mut(|s| s.peak = s.current);
            ok()
        }
        "get_traced_memory" => {
            let (current, peak) = DATA.with_borrow(|s| (s.current, s.peak));
            Ok(V::tuple(vec![V::int(current as i64), V::int(peak as i64)]))
        }
        "get_traceback_limit" => Ok(V::int(DATA.with_borrow(|s| s.limit.max(1)) as i64)),
        "get_tracemalloc_memory" => {
            let used = DATA.with_borrow(|s| {
                s.live.capacity() * size_of::<(u64, Trace)>()
                    + (s.stack.capacity()
                        + s.live.values().map(|t| t.frames.capacity()).sum::<usize>())
                        * size_of::<Site>()
            });
            Ok(V::int(used as i64))
        }
        "_get_traces" => {
            // Copy before allocating Python objects. Constructing the result
            // otherwise mutates the very table being enumerated.
            let mut traces = DATA.with_borrow(|s| s.live.values().cloned().collect::<Vec<_>>());
            // Returning map iteration order makes equivalent snapshots depend
            // on hash randomization and allocator address reuse.
            traces.sort_unstable_by_key(|t| t.sequence);
            let mut intern = HashMap::new();
            let mut rows = Vec::with_capacity(traces.len());
            for t in traces {
                let frames = intern
                    .entry(t.frames)
                    .or_insert_with_key(|sites| traceback(vm, sites));
                rows.push(V::tuple(vec![
                    V::int(0),
                    V::int(t.bytes as i64),
                    frames.clone(),
                    V::int(t.depth as i64),
                ]));
            }
            Ok(V::list(rows))
        }
        _ => Err(err("AttributeError", name)),
    }
}
