//! Last-reference drops and cycle detection enqueue work. Native callbacks run
//! only at managed safe points, outside RefCell borrows and Rust destructors.
use super::*;
use std::collections::VecDeque;

enum Job {
    Finalize(V),
    Notify(V, V),
}
thread_local! {
    static ACTIVE:Cell<bool>=const{Cell::new(false)};
    static BUSY:Cell<bool>=const{Cell::new(false)};
    static PENDING_JOB:Cell<bool>=const{Cell::new(false)};
    static JOBS:RefCell<VecDeque<Job>>=const{RefCell::new(VecDeque::new())};
    static AUTOMATIC:Cell<bool>=const{Cell::new(true)};
}
pub fn enable() {
    ACTIVE.set(true);
}
pub fn automatic() -> bool {
    AUTOMATIC.get()
}
pub fn set_automatic(state: bool) {
    AUTOMATIC.set(state)
}

impl Obj {
    fn user_finalizer_flag(&self) -> Option<&Cell<bool>> {
        match self {
            Obj::Instance { finalized, .. } => Some(finalized),
            Obj::Exception(e) => Some(&e.finalized),
            _ => None,
        }
    }
    pub fn finalized(&self) -> bool {
        match self {
            Obj::Generator(g) => g.finalized.get(),
            _ => self.user_finalizer_flag().is_some_and(Cell::get),
        }
    }
    fn needs_finalizer(&self) -> bool {
        match self {
            Obj::Instance {
                class,
                finalized,
                payload,
                ..
            } => {
                !finalized.get()
                    && (matches!(class.borrow().obj(),Some(Obj::Class(c)) if c.has_finalizer.get())
                        || matches!(payload.obj(),Some(Obj::Future(f)) if f.try_borrow().is_ok_and(|s|s.needs_report(true))))
            }
            Obj::Exception(e) => {
                !e.finalized.get()
                    && matches!(e.class.obj(),Some(Obj::Class(c)) if c.has_finalizer.get())
            }
            Obj::Future(f) => f.try_borrow().is_ok_and(|s| s.needs_report(false)),
            Obj::BufferExport { view, .. } => !view.borrow().is_none(),
            Obj::Await(cell) => cell
                .try_borrow()
                .is_ok_and(|a| matches!(&*a, tasks::Await::Next { first: Some(_), .. })),
            Obj::Generator(g) => {
                (g.started.get() || g.coroutine)
                    && !g.running.get()
                    && !g.finalized.get()
                    && g.state.try_borrow().is_ok_and(|s| s.is_some())
            }
            _ => false,
        }
    }
}
fn queue(job: Job) {
    JOBS.with_borrow_mut(|jobs| jobs.push_back(job));
    PENDING_JOB.set(true);
}
pub(super) fn notify(reference: V, callback: V) {
    queue(Job::Notify(reference, callback));
}

pub(super) unsafe fn release_one(ptr: *const Obj) {
    // SAFETY: release transfers exactly one owning count. Transfer that same
    // count into the queue if a callback is needed. No count is fabricated.
    let held = unsafe { Rc::from_raw(ptr) };
    if ACTIVE.get() && Rc::strong_count(&held) == 1 {
        if held.needs_finalizer() {
            queue(Job::Finalize(V::from_rc(held)));
            return;
        }
        if weak::watching() {
            weak::expire(ptr as u64, None);
        }
    }
    drop(held);
}
fn finalize(cx: &mut Vm, obj: &V) -> Py {
    match obj.obj() {
        // Mark before calling the hook so resurrected objects run it only once.
        Some(value)
            if value
                .user_finalizer_flag()
                .is_some_and(|f| !f.replace(true)) =>
        {
            if let Some(hook) = cx.special(obj, "__del__")? {
                if let Err(error) = cx.call0(&hook) {
                    if error.is_unsupported() {
                        return Err(error);
                    }
                    let function = if let Some(Obj::Bound(f, _)) = hook.obj() {
                        f
                    } else {
                        &hook
                    };
                    let label = cx.repr(function).unwrap_or_else(|_| "__del__".into());
                    cx.unraisable(
                        &format!("Exception ignored while calling deallocator {label}"),
                        &error,
                        &V::NONE,
                    );
                }
            } else if matches!(obj.storage().obj(), Some(Obj::Future(_))) {
                return cx.report_future(obj);
            }
            ok()
        }
        Some(Obj::Future(_)) => cx.report_future(obj),
        Some(Obj::BufferExport {
            source,
            view,
            temporary,
        }) => cx.finish_export(source.take(), view.take(), *temporary),
        Some(Obj::Await(cell)) => {
            let kind = cell.borrow().kind();
            if let tasks::Await::Next {
                op,
                generator,
                first: Some(_),
                ..
            } = cell.replace(tasks::Await::Done(kind))
            {
                let op = if op == "anext" { "asend" } else { op };
                let name = cx.get_attr(&generator, "__qualname__")?;
                cx.warn(
                    "RuntimeWarning",
                    &format!(
                        "coroutine method '{op}' of '{}' was never awaited",
                        name.as_str()?
                    ),
                    1,
                )?;
            }
            ok()
        }
        Some(Obj::Generator(g)) if !g.finalized.replace(true) => cx.finalize_generator(obj),
        _ => ok(),
    }
}

fn drain(cx: &mut Vm) {
    while let Some(job) = JOBS.with_borrow_mut(VecDeque::pop_front) {
        let result = match job {
            Job::Finalize(o) => finalize(cx, &o),
            Job::Notify(reference, callback) => cx.call1(&callback, &reference),
        };
        if let Err(error) = result {
            if error.is_unsupported() {
                if cx.unsupported.is_none() {
                    cx.unsupported = error;
                }
            } else {
                cx.unraisable("Exception ignored in object finalization", &error, &V::NONE);
            }
        }
    }
    PENDING_JOB.set(false);
}

// N=1 forces a full collection at every safe point. Large imported
// graphs can use a periodic full collection without changing normal GC.
fn stress_due() -> bool {
    match STRESS_LEFT.get() {
        0 => false,
        1 => {
            STRESS_LEFT.set(STRESS.get());
            STRESS_COUNT.update(|n| n + 1);
            true
        }
        left => {
            STRESS_LEFT.set(left - 1);
            false
        }
    }
}
pub fn check(cx: &mut Vm) {
    if BUSY.get() {
        return;
    }
    if AUTOMATIC.get() && stress_due() {
        collect_generation(cx, 2);
    } else if AUTOMATIC.get() && NEXT.get() {
        collect_generation(cx, generations::due());
    } else if PENDING_JOB.get() {
        BUSY.set(true);
        drain(cx);
        BUSY.set(false);
    }
}
pub fn collect_with(cx: &mut Vm) -> usize {
    collect_generation(cx, 2)
}
pub fn collect_generation(cx: &mut Vm, generation: i64) -> usize {
    if BUSY.replace(true) {
        return 0;
    }
    if debug() & 1 != 0 {
        eprintln!("gc: collecting generation {generation}...")
    }
    cx.gc_event("start", generation, generations::Report::default());
    if PENDING_JOB.get() {
        drain(cx)
    }
    let report = super::collect_inner(Some(cx), generation as u8);
    generations::record(generation as usize, report);
    cx.gc_event("stop", generation, report);
    if debug() & 1 != 0 {
        eprintln!(
            "gc: done, {} unreachable, 0 uncollectable, {:.4}s elapsed",
            report.collected, report.duration
        )
    }
    if PENDING_JOB.get() {
        drain(cx)
    }
    BUSY.set(false);
    report.collected
}

pub(super) fn cycles(cx: &mut Vm, items: &[Rc<Obj>], dead: &[bool]) -> bool {
    let mut needs_recheck = false;
    if weak::watching() {
        let unreachable = items
            .iter()
            .zip(dead)
            .filter(|(_, d)| **d)
            .map(|(v, _)| Rc::as_ptr(v) as u64)
            .collect::<HashSet<_>>();
        for &id in &unreachable {
            weak::expire(id, Some(&unreachable));
        }
        if PENDING_JOB.get() {
            drain(cx);
            needs_recheck = true;
        }
    }
    for (obj, d) in items.iter().zip(dead) {
        if *d && obj.needs_finalizer() {
            queue(Job::Finalize(V::from_rc(obj.clone())));
            needs_recheck = true;
        }
    }
    if PENDING_JOB.get() {
        drain(cx);
    }
    needs_recheck
}
pub fn shutdown(cx: &mut Vm) {
    collect_with(cx);
    BUSY.set(true);
    // Keep modules intact while the last reachable hooks are executed. Don't
    // re-enter native methods while the runtime itself is being dropped.
    let items = snapshot(generations::PERMANENT);
    for o in &items {
        if o.needs_finalizer() {
            queue(Job::Finalize(V::from_rc(o.clone())));
        }
    }
    release_snapshot(items);
    drain(cx);
    ACTIVE.set(false);
    weak::reset();
    BUSY.set(false);
}
