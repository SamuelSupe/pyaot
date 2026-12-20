//! Three collectable ages plus a permanent generation. Edges from older
//! generations contribute external RC roots in a partial collection.
use super::*;

pub(super) const PERMANENT: u8 = 3;
pub(super) const SAVE_ALL: i64 = 32;
#[derive(Clone, Copy, Default)]
pub(super) struct Report {
    pub(super) candidates: usize,
    pub(super) collected: usize,
    pub(super) duration: f64,
}
#[derive(Clone, Copy, Default)]
struct History {
    collections: usize,
    total: Report,
}

thread_local! {
    static DEBUG:Cell<i64>=const{Cell::new(0)};
    static HISTORY:Cell<[History;3]>=Cell::new([History::default();3]);
    static SINCE:Cell<[usize;3]>=const{Cell::new([0;3])};
}
pub fn debug() -> i64 {
    DEBUG.get()
}
pub fn set_debug(flags: i64) {
    DEBUG.set(flags)
}
pub fn counts() -> [usize; 3] {
    let mut counts = SINCE.get();
    counts[0] = live().saturating_sub(counts[0]);
    counts
}
pub(super) fn due() -> i64 {
    let counters = SINCE.get();
    let limit = THRESHOLDS.get();
    if counters[2] as i64 > limit[2] {
        2
    } else if counters[1] as i64 > limit[1] {
        1
    } else {
        0
    }
}
pub(super) fn record(generation: usize, info: Report) {
    HISTORY.update(|mut history| {
        let entry = &mut history[generation];
        entry.collections += 1;
        entry.total.candidates += info.candidates;
        entry.total.collected += info.collected;
        entry.total.duration += info.duration;
        history
    });
    let base = live();
    SINCE.update(|mut counts| {
        counts[..=generation].fill(0);
        counts[0] = base;
        if generation < 2 {
            counts[generation + 1] += 1
        }
        counts
    });
}
impl Report {
    pub(super) fn fields(self) -> V {
        let data = V::dict();
        data.put("collected", V::int(self.collected as i64));
        data.put("uncollectable", V::int(0));
        data.put("candidates", V::int(self.candidates as i64));
        data.put("duration", V::float(self.duration));
        data
    }
}
pub fn stats() -> V {
    V::list(
        HISTORY
            .get()
            .iter()
            .map(|entry| {
                let d = entry.total.fields();
                d.put("collections", V::int(entry.collections as i64));
                d
            })
            .collect(),
    )
}
pub fn freeze(on: bool) {
    TRACKED.with_borrow_mut(|slots| {
        for slot in slots {
            if on {
                slot.generation = PERMANENT
            } else if slot.generation == PERMANENT {
                slot.generation = 2
            }
        }
    })
}
pub fn frozen_count() -> usize {
    TRACKED.with_borrow(|slots| {
        slots
            .iter()
            .filter(|s| s.generation == PERMANENT && s.weak.strong_count() != 0)
            .count()
    })
}
