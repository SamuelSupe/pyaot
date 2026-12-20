//! Decode the layout produced by the bundled Python 3.15 re._compiler.
//! Offsets are word indices in the source stream. Operands and unreachable
//! metadata stay Invalid, so an invalid target cannot execute them as code.
use super::*;

const FAILURE: u32 = 0;
const SUCCESS: u32 = 1;
const ANY: u32 = 2;
const ANY_ALL: u32 = 3;
const ASSERT: u32 = 4;
const ASSERT_NOT: u32 = 5;
const AT: u32 = 6;
const BRANCH: u32 = 7;
const CATEGORY: u32 = 8;
const CHARSET: u32 = 9;
const BIGCHARSET: u32 = 10;
const GROUPREF: u32 = 11;
const GROUPREF_EXISTS: u32 = 12;
const IN: u32 = 13;
const INFO: u32 = 14;
const JUMP: u32 = 15;
const LITERAL: u32 = 16;
const MARK: u32 = 17;
const MAX_UNTIL: u32 = 18;
const MIN_UNTIL: u32 = 19;
const NOT_LITERAL: u32 = 20;
const NEGATE: u32 = 21;
const RANGE: u32 = 22;
const REPEAT: u32 = 23;
const REPEAT_ONE: u32 = 24;
const MIN_REPEAT_ONE: u32 = 26;
const ATOMIC_GROUP: u32 = 27;
const POSSESSIVE_REPEAT: u32 = 28;
const POSSESSIVE_REPEAT_ONE: u32 = 29;
const GROUPREF_IGNORE: u32 = 30;
const IN_IGNORE: u32 = 31;
const LITERAL_IGNORE: u32 = 32;
const NOT_LITERAL_IGNORE: u32 = 33;
const GROUPREF_LOC_IGNORE: u32 = 34;
const IN_LOC_IGNORE: u32 = 35;
const LITERAL_LOC_IGNORE: u32 = 36;
const NOT_LITERAL_LOC_IGNORE: u32 = 37;
const GROUPREF_UNI_IGNORE: u32 = 38;
const IN_UNI_IGNORE: u32 = 39;
const LITERAL_UNI_IGNORE: u32 = 40;
const NOT_LITERAL_UNI_IGNORE: u32 = 41;
const RANGE_UNI_IGNORE: u32 = 42;

pub(super) fn invalid() -> V {
    err("RuntimeError", "invalid SRE code")
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Fold {
    Exact,
    Ascii,
    Locale,
    Unicode,
}
impl Fold {
    fn for_op(op: u32) -> Self {
        match op {
            GROUPREF_IGNORE..=NOT_LITERAL_IGNORE => Self::Ascii,
            GROUPREF_LOC_IGNORE..=NOT_LITERAL_LOC_IGNORE => Self::Locale,
            GROUPREF_UNI_IGNORE..=NOT_LITERAL_UNI_IGNORE => Self::Unicode,
            _ => Self::Exact,
        }
    }
    pub fn lower(self, c: u32) -> u32 {
        if self == Self::Exact {
            return c;
        }
        if c < 128 {
            return (c as u8).to_ascii_lowercase() as u32;
        }
        if self == Self::Unicode {
            return char::from_u32(c).map_or(c, |s| s.to_lowercase().next().unwrap() as u32);
        }
        c
    }
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Greed {
    Greedy,
    Lazy,
    Possessive,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Boundary {
    Positive,
    Negative,
    Atomic,
}

pub(super) enum Atom {
    Any(bool),
    Char(u32, Fold, bool),
    Category(u32),
    Set(Box<CharSet>, Fold),
}
pub(super) struct CharSet {
    pub negative: bool,
    pub members: Vec<Member>,
}
pub(super) enum Member {
    Char(u32),
    Range(u32, u32, bool),
    Category(u32),
    Bits(Box<[u32]>),
    Pages(Box<[u32]>),
}
pub(super) enum Op {
    Invalid,
    Fail,
    End,
    Consume(Atom, usize),
    At(u32),
    Mark(usize),
    Backref(usize, Fold),
    Cond(usize, usize),
    Jump(usize),
    Split(usize),
    Barrier {
        kind: Boundary,
        back: usize,
        entry: usize,
        next: usize,
    },
    Single {
        atom: Atom,
        min: usize,
        max: usize,
        kind: Greed,
        next: usize,
    },
    StartLoop(usize),
    Loop {
        entry: usize,
        min: usize,
        max: usize,
        kind: Greed,
    },
}

pub struct Pattern {
    pub(super) ops: Vec<Op>,
    pub(super) entry: usize,
    pub(super) minimum: usize,
    pub(super) names: Vec<Option<String>>,
    pub(crate) binary: Option<bool>,
    pub(crate) flags: i64,
    pub(crate) words: Vec<u32>,
}
impl Pattern {
    pub fn captures_len(&self) -> usize {
        self.names.len()
    }
    pub fn capture_names(&self) -> impl Iterator<Item = Option<&str>> {
        self.names.iter().map(Option::as_deref)
    }
}
struct Builder<'a> {
    words: &'a [u32],
    ops: Vec<Op>,
    groups: usize,
}
impl Builder<'_> {
    fn word(&self, i: usize) -> Py<u32> {
        self.words.get(i).copied().ok_or_else(invalid)
    }
    fn count(&self, i: usize) -> Py<usize> {
        Ok(self.word(i)? as usize)
    }
    fn offset(&self, base: usize, stop: usize) -> Py<usize> {
        let skip = self.count(base)?;
        if skip == 0 || skip > stop.saturating_sub(base) {
            return Err(invalid());
        }
        Ok(base + skip)
    }
    fn group(&self, i: usize) -> Py<usize> {
        let g = self.count(i)?;
        if g >= self.groups {
            return Err(invalid());
        }
        Ok(g)
    }
    fn category(&self, i: usize) -> Py<u32> {
        let tag = self.word(i)?;
        if tag >= 18 {
            return Err(invalid());
        }
        Ok(tag)
    }
    fn charset(&self, mut pos: usize, stop: usize) -> Py<CharSet> {
        let mut negative = false;
        let mut members = Vec::new();
        while pos < stop {
            let op = self.word(pos)?;
            pos += 1;
            let term = match op {
                FAILURE if pos == stop => return Ok(CharSet { negative, members }),
                NEGATE => {
                    negative = !negative;
                    continue;
                }
                LITERAL => {
                    pos += 1;
                    Member::Char(self.word(pos - 1)?)
                }
                CATEGORY => {
                    pos += 1;
                    Member::Category(self.category(pos - 1)?)
                }
                RANGE | RANGE_UNI_IGNORE => {
                    pos += 2;
                    Member::Range(
                        self.word(pos - 2)?,
                        self.word(pos - 1)?,
                        op == RANGE_UNI_IGNORE,
                    )
                }
                CHARSET => {
                    let slice = self.words.get(pos..pos + 8).ok_or_else(invalid)?;
                    pos += 8;
                    Member::Bits(slice.into())
                }
                BIGCHARSET => {
                    let count = self.count(pos)?;
                    pos += 1;
                    if !(1..=256).contains(&count) {
                        return Err(invalid());
                    }
                    let end = pos + 64 + count * 8;
                    let slice = self.words.get(pos..end).ok_or_else(invalid)?;
                    if slice[..64]
                        .iter()
                        .flat_map(|x| x.to_le_bytes())
                        .any(|b| b as usize >= count)
                    {
                        return Err(invalid());
                    }
                    pos = end;
                    Member::Pages(slice.into())
                }
                _ => return Err(invalid()),
            };
            members.push(term);
        }
        Err(invalid())
    }
    fn atom(&self, pc: usize, end: usize) -> Py<(Atom, usize)> {
        let op = self.word(pc)?;
        let fold = Fold::for_op(op);
        Ok(match op {
            ANY | ANY_ALL => (Atom::Any(op == ANY_ALL), pc + 1),
            CATEGORY => (Atom::Category(self.category(pc + 1)?), pc + 2),
            LITERAL
            | LITERAL_IGNORE
            | LITERAL_LOC_IGNORE
            | LITERAL_UNI_IGNORE
            | NOT_LITERAL
            | NOT_LITERAL_IGNORE
            | NOT_LITERAL_LOC_IGNORE
            | NOT_LITERAL_UNI_IGNORE => {
                let negative = matches!(
                    op,
                    NOT_LITERAL
                        | NOT_LITERAL_IGNORE
                        | NOT_LITERAL_LOC_IGNORE
                        | NOT_LITERAL_UNI_IGNORE
                );
                (Atom::Char(self.word(pc + 1)?, fold, negative), pc + 2)
            }
            IN | IN_IGNORE | IN_LOC_IGNORE | IN_UNI_IGNORE => {
                let stop = self.offset(pc + 1, end)?;
                (Atom::Set(Box::new(self.charset(pc + 2, stop)?), fold), stop)
            }
            _ => return Err(invalid()),
        })
    }
    fn block(&mut self, mut pc: usize, end: usize, depth: usize) -> Py<()> {
        if depth > 256 {
            return Err(err(
                "RecursionError",
                "regular expression is too deeply nested",
            ));
        }
        while pc < end {
            let start = pc;
            let op = self.word(pc)?;
            let node = match op {
                SUCCESS => {
                    pc += 1;
                    Op::End
                }
                FAILURE => {
                    pc += 1;
                    Op::Fail
                }
                MARK => {
                    let slot = self.count(pc + 1)?;
                    if slot >= 2 * self.groups {
                        return Err(invalid());
                    }
                    pc += 2;
                    Op::Mark(slot)
                }
                AT => {
                    let tag = self.word(pc + 1)?;
                    if tag >= 12 {
                        return Err(invalid());
                    }
                    pc += 2;
                    Op::At(tag)
                }
                GROUPREF | GROUPREF_IGNORE | GROUPREF_LOC_IGNORE | GROUPREF_UNI_IGNORE => {
                    let g = self.group(pc + 1)?;
                    pc += 2;
                    Op::Backref(g, Fold::for_op(op))
                }
                GROUPREF_EXISTS => {
                    let g = self.group(pc + 1)?;
                    let no = pc + 1 + self.count(pc + 2)?;
                    pc += 3;
                    if no < pc || no > end {
                        return Err(invalid());
                    }
                    Op::Cond(g, no)
                }
                JUMP => {
                    let target = self.offset(pc + 1, end)?;
                    pc += 2;
                    Op::Jump(target)
                }
                BRANCH => {
                    pc += 1;
                    while self.word(pc)? != FAILURE {
                        let next = self.offset(pc, end)?;
                        if next < pc + 3 || self.word(next - 2)? != JUMP {
                            return Err(invalid());
                        }
                        let tail = self.offset(next - 1, end)?;
                        self.ops[pc] = Op::Split(next);
                        self.block(pc + 1, next - 2, depth + 1)?;
                        self.ops[next - 2] = Op::Jump(tail);
                        pc = next;
                    }
                    if pc >= end {
                        return Err(invalid());
                    }
                    self.ops[pc] = Op::Fail;
                    pc += 1;
                    Op::Jump(start + 1)
                }
                ASSERT | ASSERT_NOT | ATOMIC_GROUP => {
                    let next = self.offset(pc + 1, end)?;
                    let kind = match op {
                        ASSERT => Boundary::Positive,
                        ASSERT_NOT => Boundary::Negative,
                        _ => Boundary::Atomic,
                    };
                    let entry = pc + if op == ATOMIC_GROUP { 2 } else { 3 };
                    let back = if op == ATOMIC_GROUP {
                        0
                    } else {
                        self.count(pc + 2)?
                    };
                    if next <= entry || self.word(next - 1)? != SUCCESS {
                        return Err(invalid());
                    }
                    self.block(entry, next, depth + 1)?;
                    pc = next;
                    Op::Barrier {
                        kind,
                        back,
                        entry,
                        next,
                    }
                }
                REPEAT_ONE
                | MIN_REPEAT_ONE
                | POSSESSIVE_REPEAT_ONE
                | REPEAT
                | POSSESSIVE_REPEAT => {
                    let stop = self.offset(pc + 1, end)?;
                    let min = self.count(pc + 2)?;
                    let max = self.count(pc + 3)?;
                    if min > max || stop < pc + 4 {
                        return Err(invalid());
                    }
                    let entry = pc + 4;
                    if matches!(op, REPEAT | POSSESSIVE_REPEAT) {
                        if stop >= end {
                            return Err(invalid());
                        }
                        let kind = match (op, self.word(stop)?) {
                            (REPEAT, MAX_UNTIL) => Greed::Greedy,
                            (REPEAT, MIN_UNTIL) => Greed::Lazy,
                            (POSSESSIVE_REPEAT, SUCCESS) => Greed::Possessive,
                            _ => return Err(invalid()),
                        };
                        self.block(entry, stop, depth + 1)?;
                        self.ops[stop] = Op::Loop {
                            entry,
                            min,
                            max,
                            kind,
                        };
                        pc = stop + 1;
                        Op::StartLoop(stop)
                    } else {
                        let (atom, after) = self.atom(entry, stop)?;
                        if after + 1 != stop || self.word(after)? != SUCCESS {
                            return Err(invalid());
                        }
                        let kind = match op {
                            REPEAT_ONE => Greed::Greedy,
                            MIN_REPEAT_ONE => Greed::Lazy,
                            _ => Greed::Possessive,
                        };
                        pc = stop;
                        Op::Single {
                            atom,
                            min,
                            max,
                            kind,
                            next: stop,
                        }
                    }
                }
                _ => {
                    let (atom, next) = self.atom(pc, end)?;
                    pc = next;
                    Op::Consume(atom, next)
                }
            };
            self.ops[start] = node;
        }
        if pc != end {
            return Err(invalid());
        }
        Ok(())
    }
}

pub(super) fn decode(
    words: Vec<u32>,
    names: Vec<Option<String>>,
    binary: Option<bool>,
    flags: i64,
) -> Py<Pattern> {
    if words.last() != Some(&SUCCESS) || names.is_empty() {
        return Err(invalid());
    }
    let groups = names.len() - 1;
    let mut ops = Vec::new();
    ops.try_reserve_exact(words.len())
        .map_err(|_| err("MemoryError", "regular expression is too large"))?;
    ops.resize_with(words.len(), || Op::Invalid);
    let mut builder = Builder {
        words: &words,
        ops,
        groups,
    };
    let (entry, minimum) = if words.first() == Some(&INFO) {
        let start = builder.offset(1, words.len() - 1)?;
        if start < 5 {
            return Err(invalid());
        }
        (start, builder.count(3)?)
    } else {
        (0, 0)
    };
    builder.block(entry, words.len(), 0)?;
    let ops = builder.ops;
    Ok(Pattern {
        ops,
        entry,
        minimum,
        names,
        binary,
        flags,
        words,
    })
}
