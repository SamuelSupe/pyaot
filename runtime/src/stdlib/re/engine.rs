//! Leftmost-first matching. Choices record a position and a capture journal
//! boundary, never a Rust call frame. Assertions and atomic groups discard
//! their private choices on completion. Single-character repeats use a single
//! range of retry positions even on a multi-megabyte subject.
use super::{syntax::*, *};

#[derive(Clone, Copy)]
pub(super) enum Input<'a> {
    Ascii(&'a [u8]),
    Wide(&'a [u32]),
}
impl Input<'_> {
    fn len(self) -> usize {
        match self {
            Self::Ascii(s) => s.len(),
            Self::Wide(s) => s.len(),
        }
    }
    fn at(self, i: usize) -> u32 {
        match self {
            Self::Ascii(s) => s[i] as u32,
            Self::Wide(s) => s[i],
        }
    }
    fn test(self, pos: usize, tag: u32) -> bool {
        let end = self.len();
        match tag {
            0 | 2 => pos == 0,
            1 => pos == 0 || self.at(pos - 1) == 10,
            5 => pos == end || pos + 1 == end && self.at(pos) == 10,
            6 => pos == end || self.at(pos) == 10,
            7 => pos == end,
            _ => {
                let cat = match tag {
                    10 | 11 => 14,
                    8 | 9 => 8,
                    _ => 4,
                };
                let left = pos > 0 && category(cat, self.at(pos - 1));
                let right = pos < end && category(cat, self.at(pos));
                (left != right) == matches!(tag, 3 | 8 | 10)
            }
        }
    }
}
fn category(tag: u32, c: u32) -> bool {
    let ascii = c < 128;
    let u = c as u8;
    let positive = match tag / 2 {
        0 => ascii && u.is_ascii_digit(),
        1 => matches!(c, 9..=13 | 32),
        2 | 4 => ascii && (u.is_ascii_alphanumeric() || u == b'_'),
        3 => c == 10,
        5 => pyaot_unicode::properties_of(c).decimal().is_some(),
        6 => pyaot_unicode::properties_of(c).space(),
        7 => {
            if ascii {
                u.is_ascii_alphanumeric() || u == b'_'
            } else {
                let row = pyaot_unicode::properties_of(c);
                row.alpha() || row.numeric().is_some()
            }
        }
        8 => matches!(c,10..=13|28..=30|0x85|0x2028|0x2029),
        _ => false,
    };
    positive == (tag & 1 == 0)
}
fn uppercase(c: u32) -> u32 {
    char::from_u32(c).map_or(c, |s| s.to_uppercase().next().unwrap() as u32)
}
pub(super) fn iscased(c: u32) -> bool {
    c != Fold::Unicode.lower(c) || c != uppercase(c)
}
fn bit(bits: &[u32], c: u32) -> bool {
    bits[(c / 32) as usize] & (1 << (c % 32)) != 0
}
impl CharSet {
    fn accepts(&self, c: u32) -> bool {
        let found = self.members.iter().any(|entry| match entry {
            Member::Char(x) => *x == c,
            Member::Range(lo, hi, both) => {
                (*lo..=*hi).contains(&c) || *both && (*lo..=*hi).contains(&uppercase(c))
            }
            Member::Category(tag) => category(*tag, c),
            Member::Bits(bits) => c < 256 && bit(bits, c),
            Member::Pages(data) => {
                c <= 0xffff && {
                    let hi = (c >> 8) as usize;
                    let page = data[hi / 4].to_le_bytes()[hi % 4] as usize;
                    bit(&data[64 + page * 8..], c & 255)
                }
            }
        });
        found != self.negative
    }
}
impl Atom {
    fn accepts(&self, c: u32) -> bool {
        match self {
            Self::Any(all) => *all || c != 10,
            Self::Category(tag) => category(*tag, c),
            Self::Char(n, fold, neg) => {
                let literal = if *fold == Fold::Locale {
                    fold.lower(*n)
                } else {
                    *n
                };
                (fold.lower(c) == literal) != *neg
            }
            Self::Set(set, fold) => {
                if *fold == Fold::Locale && c < 128 {
                    // The locale is C or UTF-8 for byte streams.
                    let a = fold.lower(c);
                    let b = (c as u8).to_ascii_uppercase() as u32;
                    if set.negative {
                        set.accepts(a) && set.accepts(b)
                    } else {
                        set.accepts(a) || set.accepts(b)
                    }
                } else {
                    set.accepts(fold.lower(c))
                }
            }
        }
    }
}
#[derive(Clone)]
struct Repeat {
    parent: Option<Rc<Self>>,
    id: usize,
    count: usize,
    previous: Option<usize>,
    floor: usize,
}
#[derive(Clone, Copy)]
enum Resume {
    At(usize),
    Range { next: usize, low: usize },
    Lazy { source: usize, high: usize },
    Cut { next: usize, floor: usize },
    Boundary(Boundary, usize),
}
struct Choice {
    action: Resume,
    pos: usize,
    undo: usize,
    repeat: Option<Rc<Repeat>>,
    boundary: Option<usize>,
}
#[derive(Default)]
struct State {
    stack: Vec<Choice>,
    marks: Vec<Option<usize>>,
    changes: Vec<(usize, Option<usize>, Option<usize>)>,
    last: Option<usize>,
    repeat: Option<Rc<Repeat>>,
    boundary: Option<usize>,
}
pub(super) struct Capture {
    pub spans: Vec<Option<(usize, usize)>>,
    pub last: Option<usize>,
}
impl State {
    fn reset(&mut self) {
        self.stack.clear();
        self.marks.fill(None);
        self.changes.clear();
        self.last = None;
        self.repeat = None;
        self.boundary = None;
    }
    fn group(&self, group: usize) -> Option<(usize, usize)> {
        let (start, end) = (self.marks[group * 2]?, self.marks[group * 2 + 1]?);
        (start <= end).then_some((start, end))
    }
    fn capture(&self, start: usize, end: usize) -> Capture {
        let spans = std::iter::once(Some((start, end)))
            .chain((0..self.marks.len() / 2).map(|i| self.group(i)))
            .collect();
        Capture {
            spans,
            last: self.last,
        }
    }
    fn mark(&mut self, i: usize, pos: usize) {
        if !self.stack.is_empty() {
            self.changes.push((i, self.marks[i], self.last))
        }
        self.marks[i] = Some(pos);
        if i % 2 == 1 {
            self.last = Some(i / 2 + 1)
        }
    }
    fn push(&mut self, action: Resume, pos: usize, repeat: Option<Rc<Repeat>>) {
        self.stack.push(Choice {
            action,
            pos,
            undo: self.changes.len(),
            repeat,
            boundary: self.boundary,
        })
    }
    fn save(&mut self, action: Resume, pos: usize) {
        self.push(action, pos, self.repeat.clone())
    }
    fn discard(&mut self, floor: usize) {
        self.stack.truncate(floor);
        if self.stack.is_empty() {
            self.changes.clear()
        }
    }
    fn retry(&mut self, ops: &[Op], data: Input<'_>) -> Option<(usize, usize)> {
        while let Some(Choice {
            action,
            pos,
            undo,
            repeat,
            boundary,
        }) = self.stack.pop()
        {
            while self.changes.len() > undo {
                let (slot, old, last) = self.changes.pop().unwrap();
                self.marks[slot] = old;
                self.last = last;
            }
            self.repeat = repeat;
            self.boundary = boundary;
            match action {
                Resume::At(next) | Resume::Boundary(Boundary::Negative, next) => {
                    return Some((next, pos));
                }
                Resume::Boundary(..) => continue,
                Resume::Cut { next, floor } => {
                    self.discard(floor);
                    return Some((next, pos));
                }
                Resume::Range { next, low } => {
                    if pos > low {
                        self.save(action, pos - 1)
                    }
                    return Some((next, pos));
                }
                Resume::Lazy { source, high } => {
                    let Op::Single { ref atom, next, .. } = ops[source] else {
                        unreachable!()
                    };
                    if pos < high && atom.accepts(data.at(pos)) {
                        if pos + 1 < high {
                            self.save(action, pos + 1)
                        }
                        return Some((next, pos + 1));
                    }
                }
            }
        }
        None
    }
    fn run(
        &mut self,
        pattern: &Pattern,
        data: Input<'_>,
        start: usize,
        full: bool,
        advance: bool,
    ) -> Py<Option<Capture>> {
        let ops = &pattern.ops;
        let end = data.len();
        let (mut pc, mut pos) = (pattern.entry, start);
        loop {
            let success = match ops.get(pc).ok_or_else(invalid)? {
                Op::Invalid => return Err(invalid()),
                Op::Fail => false,
                Op::End => {
                    if let Some(index) = self.boundary {
                        self.discard(index + 1);
                        let choice = self.stack.pop().ok_or_else(invalid)?;
                        let Resume::Boundary(kind, next) = choice.action else {
                            return Err(invalid());
                        };
                        self.repeat = choice.repeat;
                        self.boundary = choice.boundary;
                        if kind != Boundary::Atomic {
                            pos = choice.pos
                        }
                        if self.stack.is_empty() {
                            self.changes.clear()
                        }
                        pc = next;
                        kind != Boundary::Negative
                    } else if (!full || pos == end) && (!advance || pos > start) {
                        return Ok(Some(self.capture(start, pos)));
                    } else {
                        false
                    }
                }
                Op::Consume(atom, next) => {
                    if pos < end && atom.accepts(data.at(pos)) {
                        pos += 1;
                        pc = *next;
                        true
                    } else {
                        false
                    }
                }
                Op::At(tag) => {
                    pc += 2;
                    data.test(pos, *tag)
                }
                Op::Mark(slot) => {
                    self.mark(*slot, pos);
                    pc += 2;
                    true
                }
                Op::Backref(g, fold) => {
                    if let Some((a, b)) = self.group(*g)
                        && b - a <= end - pos
                        && (a..b)
                            .all(|k| fold.lower(data.at(k)) == fold.lower(data.at(pos + (k - a))))
                    {
                        pos += b - a;
                        pc += 2;
                        true
                    } else {
                        false
                    }
                }
                Op::Cond(g, no) => {
                    pc = if self.group(*g).is_some() {
                        pc + 3
                    } else {
                        *no
                    };
                    true
                }
                Op::Jump(next) => {
                    pc = *next;
                    true
                }
                Op::Split(other) => {
                    if !matches!(ops[*other], Op::Fail) {
                        self.save(Resume::At(*other), pos)
                    }
                    pc += 1;
                    true
                }
                Op::Barrier {
                    kind,
                    back,
                    entry,
                    next,
                } => {
                    if pos >= *back {
                        self.save(Resume::Boundary(*kind, *next), pos);
                        self.boundary = Some(self.stack.len() - 1);
                        pc = *entry;
                        pos -= back;
                        true
                    } else {
                        pc = *next;
                        *kind == Boundary::Negative
                    }
                }
                Op::Single {
                    atom,
                    min,
                    max,
                    kind,
                    next,
                } => {
                    let low = pos + min;
                    let high = (pos + max).min(end);
                    let limit = if *kind == Greed::Lazy {
                        low.min(end)
                    } else {
                        high
                    };
                    while pos < limit && atom.accepts(data.at(pos)) {
                        pos += 1
                    }
                    if pos < low {
                        false
                    } else {
                        if *kind == Greed::Greedy && pos > low {
                            self.save(Resume::Range { next: *next, low }, pos - 1);
                        } else if *kind == Greed::Lazy && pos < high {
                            self.save(Resume::Lazy { source: pc, high }, pos);
                        }
                        pc = *next;
                        true
                    }
                }
                Op::StartLoop(head) => {
                    self.repeat = Some(Rc::new(Repeat {
                        parent: self.repeat.take(),
                        id: *head,
                        count: 0,
                        previous: None,
                        floor: self.stack.len(),
                    }));
                    pc = *head;
                    true
                }
                Op::Loop {
                    entry,
                    min,
                    max,
                    kind,
                } => {
                    let frame = self
                        .repeat
                        .take()
                        .filter(|f| f.id == pc)
                        .ok_or_else(invalid)?;
                    let enough = frame.count >= *min;
                    let more = frame.count < *max && (!enough || frame.previous != Some(pos));
                    if !more {
                        if *kind == Greed::Possessive {
                            self.discard(frame.floor)
                        }
                        self.repeat = frame.parent.clone();
                        pc += 1;
                        enough
                    } else {
                        let again = Some(Rc::new(Repeat {
                            count: frame.count + 1,
                            previous: Some(pos),
                            ..(*frame).clone()
                        }));
                        if enough && *kind == Greed::Lazy {
                            self.push(Resume::At(*entry), pos, again);
                            self.repeat = frame.parent.clone();
                            pc += 1;
                        } else {
                            if enough {
                                let exit = if *kind == Greed::Possessive {
                                    Resume::Cut {
                                        next: pc + 1,
                                        floor: frame.floor,
                                    }
                                } else {
                                    Resume::At(pc + 1)
                                };
                                self.push(exit, pos, frame.parent.clone());
                            }
                            self.repeat = again;
                            pc = *entry;
                        }
                        true
                    }
                }
            };
            if !success {
                let Some((next, at)) = self.retry(ops, data) else {
                    return Ok(None);
                };
                pc = next;
                pos = at;
            }
        }
    }
}
impl Pattern {
    pub(super) fn search(
        &self,
        data: Input<'_>,
        from: usize,
        mode: &str,
        advance: bool,
    ) -> Py<Option<Capture>> {
        let end = data.len();
        let Some(mut stop) = end.checked_sub(self.minimum) else {
            return Ok(None);
        };
        if matches!(mode, "match" | "prefixmatch" | "fullmatch") {
            stop = stop.min(from)
        }
        let first = &self.ops[self.entry];
        if matches!(first, Op::At(0 | 2)) {
            stop = 0
        }
        let mut state = State {
            marks: vec![None; 2 * (self.captures_len() - 1)],
            ..State::default()
        };
        for start in from..=stop {
            if let Op::Consume(atom, _) = first
                && (start == end || !atom.accepts(data.at(start)))
            {
                continue;
            }
            if start != from {
                state.reset()
            }
            if let Some(hit) = state.run(
                self,
                data,
                start,
                mode == "fullmatch",
                advance && start == from,
            )? {
                return Ok(Some(hit));
            }
        }
        Ok(None)
    }
}
