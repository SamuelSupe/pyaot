//! Iterator identity survives exhaustion. The cursor for a str uses a UTF-8
//! byte offset internally, but pickle state always counts Python code points.
use super::*;
pub const ITER_TYPES: &[&str] = &[
    "range_iterator",
    "longrange_iterator",
    "list_iterator",
    "list_reverseiterator",
    "tuple_iterator",
    "bytes_iterator",
    "bytearray_iterator",
    "str_iterator",
    "str_ascii_iterator",
    "callable_iterator",
    "dict_keyiterator",
    "dict_valueiterator",
    "dict_itemiterator",
    "dict_reversekeyiterator",
    "dict_reversevalueiterator",
    "dict_reverseitemiterator",
    "set_iterator",
    "generic_alias_iterator",
];

pub struct IterCell {
    pub kind: &'static str,
    inner: RefCell<I>,
}
impl std::ops::Deref for IterCell {
    type Target = RefCell<I>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}
impl IterCell {
    pub(super) fn new(state: I) -> Self {
        let kind = match &state {
            I::Range { next, stop, step }
                if !matches!((next.to_i64(),stop.to_i64(),step.to_i64()),
                (Some(a),Some(b),Some(c)) if small_range(a,b,c)) =>
            {
                "longrange_iterator"
            }
            I::Range { .. } | I::SmallRange { .. } => "range_iterator",
            I::Graphemes(..) => "GraphemeBreakIterator",
            I::Count(..) => "count",
            I::Repeat(..) => "repeat",
            I::Tool(tool) => tool.name(),
            I::Filter(..) => "filter",
            I::Map(..) => "map",
            I::Call(..) => "callable_iterator",
            I::Zip(..) => "zip",
            I::Enumerate(..) => "enumerate",
            I::Sequence {
                source, reverse, ..
            } => match source.storage().obj() {
                Some(Obj::Record { kind, .. }) if kind == "GenericAlias" => {
                    "generic_alias_iterator"
                }
                Some(Obj::List(_)) if *reverse => "list_reverseiterator",
                _ if *reverse => "reversed",
                Some(Obj::List(_)) => "list_iterator",
                Some(Obj::Tuple(_)) => "tuple_iterator",
                Some(Obj::Bytes(_)) => "bytes_iterator",
                Some(Obj::ByteArray(_)) => "bytearray_iterator",
                Some(Obj::Str(text)) if text.is_ascii() => "str_ascii_iterator",
                Some(Obj::Str(_)) => "str_iterator",
                _ => "iterator",
            },
            I::Mapping {
                source,
                view,
                reverse,
                ..
            } => {
                if source.storage().is_set() {
                    "set_iterator"
                } else {
                    match (view, reverse) {
                        (View::Keys, false) => "dict_keyiterator",
                        (View::Values, false) => "dict_valueiterator",
                        (View::Items, false) => "dict_itemiterator",
                        (View::Keys, true) => "dict_reversekeyiterator",
                        (View::Values, true) => "dict_reversevalueiterator",
                        (View::Items, true) => "dict_reverseitemiterator",
                    }
                }
            }
            _ => "iterator",
        };
        Self {
            kind,
            inner: RefCell::new(state),
        }
    }
}
fn remaining(start: BigInt, stop: BigInt, step: BigInt) -> V {
    let end = &start + sequence::range_len(&start, &stop, &step) * &step;
    V::range(start, end, step)
}
impl Vm {
    pub fn reduce_iterator(&mut self, cell: &IterCell, class: &V) -> Py {
        // Resolve the callable before snapshotting the cursor. A custom key
        // in builtins may advance or exhaust this very iterator.
        let iter = match cell.kind {
            "reversed" | "list_reverseiterator" => self.resolve_builtin("reversed")?,
            "map" | "zip" | "filter" | "enumerate" => self.classes[cell.kind].clone(),
            _ => self.resolve_builtin("iter")?,
        };
        let saved = cell.borrow().clone();
        let (factory, args, state) = match saved {
            I::SmallRange { next, stop, step } => (
                iter,
                vec![remaining(next.into(), stop.into(), step.into())],
                Some(V::NONE),
            ),
            I::Range { next, stop, step } => {
                (iter, vec![remaining(next, stop, step)], Some(V::NONE))
            }
            I::Sequence { source, .. } if cell.kind == "generic_alias_iterator" => {
                (iter, vec![source], None)
            }
            I::Sequence {
                pos: 0,
                reverse: true,
                ..
            } if cell.kind == "list_reverseiterator" => (iter, vec![V::list(vec![])], None),
            I::Sequence {
                source,
                pos,
                reverse: true,
            } => (iter, vec![source], Some(V::int(pos as i64 - 1))),
            I::Sequence {
                source,
                pos,
                reverse: false,
            } => {
                let index = if let Some(s) = source.text() {
                    pytext::len(s.get(..pos).unwrap_or(s))
                } else {
                    pos
                };
                (iter, vec![source], Some(V::int(index as i64)))
            }
            I::Mapping { .. } => {
                let rest = self.collect_iter(&V::iterator(saved))?;
                (iter, vec![V::list(rest)], None)
            }
            I::Call(a, b) => (iter, vec![a, b], None),
            I::Enumerate(source, n) => (class.clone(), vec![source, V::big(n)], None),
            I::Filter(f, source) => (class.clone(), vec![f, source], None),
            I::Map(f, mut it, strict) => {
                it.insert(0, f);
                (class.clone(), it, strict.then_some(V::TRUE))
            }
            I::Zip(it, strict) => (class.clone(), it, strict.then_some(V::TRUE)),
            I::Done => {
                let empty = match cell.kind {
                    "list_iterator" | "list_reverseiterator" => V::list(vec![]),
                    "str_ascii_iterator" | "str_iterator" => V::str(""),
                    _ => V::tuple(vec![]),
                };
                (iter, vec![empty], None)
            }
            _ => return Err(ty(format!("cannot pickle '{}' object", cell.kind))),
        };
        let mut result = vec![factory, V::tuple(args)];
        result.extend(state);
        Ok(V::tuple(result))
    }
    pub fn iter_setstate(&mut self, obj: &V, args: &[V], kw: &Kw) -> Py {
        arity("__setstate__", args, 1, 1)?;
        no_kw("__setstate__", kw)?;
        let Some(Obj::Iter(cell)) = obj.obj() else {
            return Err(ty("expected iterator"));
        };
        if matches!(cell.kind, "map" | "zip") {
            let value = self.truth(&args[0])?;
            if let I::Map(_, _, strict) | I::Zip(_, strict) = &mut *cell.borrow_mut() {
                *strict = value;
            }
            return ok();
        }
        let n = self.index_integer(&args[0])?;
        let small = if cell.kind == "longrange_iterator" {
            0
        } else {
            n.to_i64()
                .ok_or_else(|| overflow("Python int too large to convert to C long"))?
        };
        let snapshot = cell.borrow().clone();
        let updated = match snapshot {
            I::SmallRange { next, stop, step } => {
                let advanced = (next as i128) + (step as i128) * (small.max(0) as i128);
                let next = if step > 0 {
                    advanced.min(stop as i128)
                } else {
                    advanced.max(stop as i128)
                } as i64;
                I::SmallRange { next, stop, step }
            }
            I::Range { next, stop, step } => {
                let offset = n
                    .max(BigInt::zero())
                    .min(sequence::range_len(&next, &stop, &step));
                I::Range {
                    next: next + offset * &step,
                    stop,
                    step,
                }
            }
            I::Sequence {
                source, reverse, ..
            } => {
                let pos = if reverse {
                    let max = self.length(&source)?;
                    (small.saturating_add(1).max(0) as usize).min(max)
                } else if let Some(text) = source.text() {
                    pytext::units(text)
                        .take(small.max(0) as usize)
                        .map(str::len)
                        .sum()
                } else {
                    small.max(0) as usize
                };
                I::Sequence {
                    source,
                    reverse,
                    pos,
                }
            }
            I::Done => return ok(),
            _ => return Err(attr_error(obj, "__setstate__")),
        };
        cell.replace(updated);
        ok()
    }
}
