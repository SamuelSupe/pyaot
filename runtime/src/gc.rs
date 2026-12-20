//! Single-threaded reference counting plus trial deletion for cycles. Temporary
//! Rust values and generated native slots contribute real strong references;
//! there is no conservative stack scan and no moving collector.
use super::*;
mod finalization;
mod generations;
mod inspection;
mod notifications;
pub(crate) mod weak;
pub use finalization::{automatic, check, collect_generation, set_automatic, shutdown};
pub use generations::{counts, debug, freeze, frozen_count, set_debug, stats};
pub use inspection::{objects, referents, referrers, with_arguments};
use std::rc::Weak;
struct Tracked {
    weak: Weak<Obj>,
    generation: u8,
}
thread_local! {
    static TRACKED:RefCell<Vec<Tracked>> = const {RefCell::new(Vec::new())};
    static THRESHOLDS:Cell<[i64;3]>=const{Cell::new([2000,10,10])};
    static LIVE:Cell<usize>=const{Cell::new(0)};
    static LIMIT:Cell<usize> = const {Cell::new(2000)};
    static STRESS:Cell<usize>=const{Cell::new(0)};
    static STRESS_LEFT:Cell<usize>=const{Cell::new(0)};
    static STRESS_COUNT:Cell<usize>=const{Cell::new(0)};
    static PROFILING:Cell<bool>=const{Cell::new(false)};
    static COUNTERS:Cell<Counters>=const{Cell::new(Counters::empty())};
    static NEXT:Cell<bool> = const {Cell::new(false)};
    static PENDING:RefCell<Vec<*const Obj>> = const {RefCell::new(Vec::new())};
    static DROPPING:Cell<bool> = const {Cell::new(false)};
}
pub fn track(o: &Rc<Obj>) {
    TRACKED.with_borrow_mut(|all| {
        // Weak slots can outlive their values. Compact the registry separately
        // from cycle detection, even when automatic collection is disabled.
        let live = LIVE.get() + 1;
        LIVE.set(live);
        if all.len().saturating_sub(live) > 4096.max(live / 2) {
            all.retain(|slot| slot.weak.strong_count() != 0);
        }
        all.push(Tracked {
            weak: Rc::downgrade(o),
            generation: 0,
        });
        if live > LIMIT.get() {
            NEXT.set(true)
        }
    })
}
pub unsafe fn release(ptr: *const Obj) {
    // SAFETY: each pointer passed here owns one count. Recursive field drops
    // transfer that count to the queue and are drained by the outer release.
    if DROPPING.replace(true) {
        PENDING.with_borrow_mut(|q| q.push(ptr));
        return;
    }
    unsafe { finalization::release_one(ptr) }
    while let Some(p) = PENDING.with_borrow_mut(Vec::pop) {
        unsafe { finalization::release_one(p) }
    }
    DROPPING.set(false);
}
impl Obj {
    pub fn tracked(&self) -> bool {
        !matches!(
            self,
            Obj::Float(_)
                | Obj::Big(_)
                | Obj::Complex(..)
                | Obj::Str(_)
                | Obj::Bytes(_)
                | Obj::ByteArray(_)
                | Obj::Tls(_)
                | Obj::Random(_)
                | Obj::Hash(_)
                | Obj::Sql(_)
                | Obj::Xml(_)
                | Obj::Packed(_)
                | Obj::Semaphore(_)
                | Obj::Mapped(_)
                | Obj::ZStream(_)
                | Obj::Range(..)
                | Obj::Native(_)
                | Obj::Lazy(..)
                | Obj::Sentinel(_)
        )
    }
    fn visit(&self, mut f: impl FnMut(&V)) {
        let mut cell = |v: &RefCell<V>| {
            if let Ok(x) = v.try_borrow() {
                f(&x);
            }
        };
        match self {
            Obj::BufferExport { source, view, .. } => {
                cell(source);
                cell(view);
            }
            Obj::Memory(m) => {
                cell(&m.owner);
                cell(&m.storage);
                cell(&m.lease);
            }
            Obj::Queue(q) => {
                if let Ok(xs) = q.try_borrow() {
                    xs.iter().for_each(f)
                }
            }
            Obj::List(xs) => {
                if let Ok(xs) = xs.try_borrow() {
                    xs.iter().for_each(f)
                }
            }
            Obj::Tuple(xs) => xs.iter().for_each(f),
            Obj::Dict(m, _) | Obj::Set(m, _) => {
                if let Ok(pairs) = m.pairs.try_borrow() {
                    for (k, v) in pairs.values() {
                        f(k);
                        f(v);
                    }
                }
            }
            Obj::Property(fields) => f(fields),
            Obj::Slice(a, b, c) => {
                f(a);
                f(b);
                f(c);
            }
            Obj::Cell(v) => cell(v),
            Obj::Env(e) => {
                f(&e.cells);
                f(&e.vars);
                f(&e.parent);
                f(&e.globals);
                f(&e.builtins);
            }
            Obj::Code { attrs, .. } => f(attrs),
            Obj::Function(g) => {
                cell(&g.closure);
                cell(&g.attrs);
                f(&g.metadata);
            }
            Obj::Class(c) => {
                cell(&c.py_name);
                cell(&c.qualname);
                cell(&c.mro_tuple);
                cell(&c.base_tuple);
                cell(&c.meta);
                f(&c.attrs);
                c.bases
                    .borrow()
                    .iter()
                    .chain(c.mro.borrow().iter())
                    .for_each(f);
            }
            Obj::WeakRef(reference) => cell(&reference.callback),
            Obj::Instance {
                class,
                attrs,
                slots,
                payload,
                ..
            } => {
                cell(class);
                cell(attrs);
                f(slots);
                f(payload);
            }
            Obj::Member(cls, ..) | Obj::Proxy(cls) | Obj::FrameLocals(cls) => f(cls),
            Obj::File(file) => {
                f(&file.attrs);
                if let Some(v) = file.buffer.get() {
                    f(v)
                }
            }
            Obj::Module { attrs, class, .. } => {
                cell(class);
                f(attrs);
            }
            Obj::Pattern(_, attrs) | Obj::Record { attrs, .. } => f(attrs),
            Obj::Bound(a, b) => {
                f(a);
                f(b);
            }
            Obj::Super(state) => state.borrow().iter().for_each(f),
            Obj::Deferred(x) | Obj::View(x, _, _) => f(x),
            Obj::Static(x, attrs) | Obj::ClassMethod(x, attrs) => {
                f(x);
                f(attrs)
            }
            Obj::Exception(e) => {
                cell(&e.context);
                cell(&e.cause);
                cell(&e.args);
                cell(&e.traceback);
                cell(&e.attrs);
                cell(&e.members);
                for site in e.trace.borrow().iter() {
                    f(&site.scope)
                }
                f(&e.class);
                f(&e.slots);
                if let Some((message, children)) = &e.group {
                    f(message);
                    f(children);
                }
            }
            Obj::Iter(it) => {
                if let Ok(it) = it.try_borrow() {
                    use IteratorState::*;
                    match &*it {
                        Tool(tool) => tool.visit(&mut f),
                        Matches(cursor) => {
                            f(&cursor.pattern);
                            f(&cursor.string);
                            f(&cursor.lease);
                        }
                        Graphemes(_, _, source)
                        | Sequence { source, .. }
                        | Mapping { source, .. }
                        | Enumerate(source, _)
                        | Repeat(source, _) => f(source),
                        Count(a, b) | Filter(a, b) | Call(a, b) => {
                            f(a);
                            f(b);
                        }
                        Map(fun, args, _) => {
                            f(fun);
                            args.iter().for_each(f);
                        }
                        Zip(args, _) => args.iter().for_each(f),
                        _ => {}
                    }
                }
            }
            Obj::Generator(g) => {
                cell(&g.result);
                if let Ok(hook) = g.async_finalizer.try_borrow()
                    && let Some(finish) = hook.as_ref()
                {
                    f(finish)
                }
                f(&g.code);
                f(&g.origin);
                for name in g.names.borrow().iter() {
                    f(name)
                }
                if let Ok(state) = g.state.try_borrow()
                    && let Some(s) = &*state
                {
                    s.frame.visit(&mut f);
                    s.registers.iter().for_each(f);
                }
            }
            Obj::Future(state) => {
                if let Ok(t) = state.try_borrow() {
                    t.visit(f);
                }
            }
            Obj::Await(state) => {
                if let Ok(a) = state.try_borrow() {
                    a.visit(f);
                }
            }
            Obj::Yielded(v) => f(v),
            Obj::Partial(state) => {
                let p = state.borrow();
                f(&p.func);
                f(&p.args);
                f(&p.keywords);
                f(&p.attrs);
            }
            _ => {}
        }
    }
    // Every cycle has at least one mutable edge. The strong snapshot keeps the
    // rest of a component alive while its mutable edges are removed.
    fn clear(&self) {
        match self {
            Obj::BufferExport { source, view, .. } => {
                source.take();
                view.take();
            }
            Obj::Memory(m) => m.release(),
            Obj::Queue(q) => {
                if let Ok(mut values) = q.try_borrow_mut() {
                    values.clear()
                }
            }
            // __dict__ may itself be a dict subclass identical to its owner.
            // Clearing the mapping contents alone cannot break that edge.
            Obj::Class(c) => {
                c.mro_tuple.take();
            }
            Obj::Instance { attrs, .. } => {
                attrs.take();
            }
            Obj::List(xs) => {
                if let Ok(mut v) = xs.try_borrow_mut() {
                    v.clear()
                }
            }
            Obj::Dict(m, _) | Obj::Set(m, _) => {
                if let Ok(mut p) = m.pairs.try_borrow_mut() {
                    p.clear()
                }
            }
            Obj::WeakRef(reference) => {
                reference.callback.take();
            }
            Obj::Cell(v) => {
                v.replace(V::UNBOUND);
            }
            Obj::Exception(e) => {
                e.attrs.take();
                e.members.take();
                e.trace.borrow_mut().clear();
                e.cause.replace(V::NONE);
                e.context.replace(V::NONE);
                e.args.replace(V::NONE);
                e.traceback.replace(V::NONE);
            }
            Obj::Future(t) => {
                t.replace(tasks::Future::default());
            }
            Obj::Await(a) => {
                a.replace(tasks::Await::Done("coroutine"));
            }
            Obj::Iter(it) => {
                it.replace(IteratorState::Done);
            }
            Obj::Generator(g) => {
                g.async_finalizer.take();
                g.state.replace(None);
                g.result.replace(V::NONE);
            }
            _ => {}
        }
    }
}
fn snapshot(age: u8) -> Vec<Rc<Obj>> {
    TRACKED.with_borrow_mut(|tracked| {
        tracked.retain(|w| w.weak.strong_count() > 0);
        tracked
            .iter()
            .filter(|slot| slot.generation <= age)
            .filter_map(|slot| slot.weak.upgrade())
            .collect::<Vec<_>>()
    })
}
fn unreachable(items: &[Rc<Obj>], candidates: Option<&HashSet<u64>>) -> Vec<bool> {
    let indices: HashMap<u64, usize> = items
        .iter()
        .enumerate()
        .map(|(i, v)| (Rc::as_ptr(v) as u64, i))
        .collect();
    let mut external: Vec<_> = items.iter().map(|v| Rc::strong_count(v) - 1).collect();
    for node in items {
        node.visit(|v| {
            if let Some(&i) = indices.get(&v.id()) {
                external[i] -= 1;
            }
        });
    }
    if let Some(eligible) = candidates {
        // Objects allocated by a callback are outside this collection. Treat
        // them as roots until the next pass, even if they form new cycles.
        for (i, node) in items.iter().enumerate() {
            if !eligible.contains(&(Rc::as_ptr(node) as u64)) {
                external[i] = 1;
            }
        }
    }
    let mut stack: Vec<_> = external
        .iter()
        .enumerate()
        .filter(|(_, n)| **n != 0)
        .map(|(i, _)| i)
        .collect();
    while let Some(i) = stack.pop() {
        items[i].visit(|v| {
            if let Some(&j) = indices.get(&v.id())
                && external[j] == 0
            {
                external[j] = 1;
                stack.push(j);
            }
        })
    }
    external.into_iter().map(|x| x == 0).collect()
}
fn release_snapshot(items: Vec<Rc<Obj>>) {
    for rc in items {
        drop(V::from_rc(rc));
    }
}

pub fn collect() -> usize {
    collect_inner(None, generations::PERMANENT).collected
}
fn collect_inner(mut cx: Option<&mut Vm>, generation: u8) -> generations::Report {
    let start = std::time::Instant::now();
    NEXT.set(false);
    let mut items = snapshot(generation);
    let candidates = items.len();
    let mut dead = unreachable(&items, None);
    if let Some(cx) = cx.as_deref_mut()
        && finalization::cycles(cx, &items, &dead)
    {
        // A hook may have published itself or one of its peers. Recompute
        // reachability before clearing any edge in the original component.
        let candidates = items
            .iter()
            .zip(&dead)
            .filter(|(_, d)| **d)
            .map(|(v, _)| Rc::as_ptr(v) as u64)
            .collect::<HashSet<_>>();
        release_snapshot(items);
        items = snapshot(generation);
        dead = unreachable(&items, Some(&candidates));
    }
    if weak::watching() {
        for (o, unreachable) in items.iter().zip(&dead) {
            if *unreachable {
                weak::clear_after_finalizers(Rc::as_ptr(o) as u64)
            }
        }
    }
    let count = inspection::collected(&items, &dead);
    let flags = debug();
    if flags & 2 != 0 {
        for (node, _) in items.iter().zip(&dead).filter(|(_, d)| **d) {
            let obj = V::from_rc(node.clone());
            eprintln!("gc: collectable <{} 0x{:x}>", obj.type_name(), obj.id());
        }
    }
    if count > 0
        && flags & generations::SAVE_ALL != 0
        && let Some(list) = cx.and_then(|vm| vm.modules.attr("gc")?.attrs()?.attr("garbage"))
        && let Ok(garbage) = list.as_list()
    {
        let ids = items
            .iter()
            .zip(&dead)
            .filter(|(_, d)| **d)
            .map(|(v, _)| Rc::as_ptr(v) as u64)
            .collect::<HashSet<_>>();
        let visible = inspection::snapshot_objects(None);
        garbage
            .borrow_mut()
            .extend(visible.into_iter().filter(|v| ids.contains(&v.id())));
        // Reachable storage of saved objects must remain intact. Internal
        // cycles with no public owner should still be reclaimed.
        dead = unreachable(&items, Some(&ids));
    }
    for (o, unreachable) in items.iter().zip(dead) {
        if unreachable {
            o.clear();
        }
    }
    release_snapshot(items);
    TRACKED.with_borrow_mut(|tracked| {
        tracked.retain_mut(|slot| {
            if slot.weak.strong_count() == 0 {
                return false;
            }
            if slot.generation <= generation {
                slot.generation = (generation + 1).min(2);
            }
            true
        });
        let t = THRESHOLDS.get()[0];
        LIMIT.set(if t <= 0 {
            usize::MAX
        } else {
            LIVE.get().saturating_add(t as usize)
        });
    });
    let elapsed = start.elapsed();
    if PROFILING.get() {
        let ns = elapsed.as_nanos() as u64;
        COUNTERS.update(|mut c| {
            c.cycles += 1;
            c.reclaimed += count;
            c.total_ns += ns;
            c.longest_ns = c.longest_ns.max(ns);
            c
        });
    }
    generations::Report {
        collected: count,
        candidates,
        duration: elapsed.as_secs_f64(),
    }
}
pub fn classes() -> Vec<V> {
    TRACKED.with_borrow(|items| {
        items
            .iter()
            .filter_map(|slot| slot.weak.upgrade())
            .filter(|o| matches!(&**o, Obj::Class(_)))
            .map(V::from_rc)
            .collect()
    })
}
pub fn live() -> usize {
    LIVE.get()
}

#[derive(Clone, Copy)]
struct Counters {
    allocated: usize,
    live: usize,
    peak: usize,
    cycles: usize,
    reclaimed: usize,
    total_ns: u64,
    longest_ns: u64,
}
impl Counters {
    const fn empty() -> Self {
        Self {
            allocated: 0,
            live: 0,
            peak: 0,
            cycles: 0,
            reclaimed: 0,
            total_ns: 0,
            longest_ns: 0,
        }
    }
}
pub fn thresholds() -> [i64; 3] {
    THRESHOLDS.get()
}
pub fn set_threshold(values: [i64; 3]) {
    THRESHOLDS.set(values);
    let count = LIVE.get();
    LIMIT.set(if values[0] <= 0 {
        usize::MAX
    } else {
        count.saturating_add(values[0] as usize)
    });
    NEXT.set(false);
}
pub fn configure() {
    finalization::enable();
    let interval = std::env::var("PYAOT_GC_STRESS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or_default();
    STRESS.set(interval);
    STRESS_LEFT.set(interval);
    STRESS_COUNT.set(0);
    PROFILING.set(std::env::var_os("PYAOT_STATS").is_some_and(|v| v == "1"));
}
pub fn allocated() {
    if PROFILING.get() {
        COUNTERS.update(|mut c| {
            c.allocated += 1;
            c.live += 1;
            c.peak = c.peak.max(c.live);
            c
        });
    }
}
impl Drop for Obj {
    fn drop(&mut self) {
        if self.tracked() {
            LIVE.update(|n| n - 1);
        }
        if allocations::enabled() {
            allocations::release(self)
        }
        if PROFILING.get() {
            COUNTERS.update(|mut c| {
                c.live -= 1;
                c
            });
        }
    }
}
pub fn report() {
    if PROFILING.get() {
        let c = COUNTERS.get();
        eprintln!(
            "pyaot-stats {}",
            serde_json::json!({
                "heap_objects":c.allocated,"peak_live":c.peak,"remaining":c.live,"tracked_remaining":live(),
                "stress_interval":STRESS.get(),"stress_collections":STRESS_COUNT.get(),
                "collections":c.cycles,"reclaimed":c.reclaimed,"gc_total_ns":c.total_ns,"gc_max_ns":c.longest_ns,
            })
        );
    }
}

/// Count references held by the language object graph. The AOT calling
/// convention also owns temporary native registers and borrowed arguments,
/// which have no counterpart in a Python frame's locals or containers.
pub fn object_references(value: &V) -> usize {
    if !value.is_heap() {
        return u32::MAX as usize;
    }
    TRACKED.with_borrow(|entries| {
        let mut count = 0;
        for obj in entries.iter().filter_map(|slot| slot.weak.upgrade()) {
            obj.visit(|edge| {
                if edge.identical(value) {
                    count += 1
                }
            });
        }
        count.max(1)
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cyclic_alias_survives_until_last_external_reference() {
        let initial = live();
        let mut head = V::list(vec![]);
        let second = V::tuple(vec![head.clone()]);
        head.as_list().unwrap().borrow_mut().push(second);
        let alias = std::mem::take(&mut head);
        collect();
        assert_eq!(alias.as_list().unwrap().borrow().len(), 1);
        assert_eq!(live(), initial + 2);
        drop(alias);
        assert_eq!(collect(), 2);
        assert_eq!(live(), initial);
    }
    #[test]
    fn release_deep_chain_on_small_stack() {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                let mut value = V::NONE;
                for _ in 0..100_000 {
                    value = V::tuple(vec![value]);
                }
                drop(value);
                assert_eq!(live(), 0);
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
