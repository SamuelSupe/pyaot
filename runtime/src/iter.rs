use super::*;
use IteratorState as I;
mod state;
mod tools;
pub use state::{ITER_TYPES, IterCell};
pub use tools::{TOOL_TYPES, Tool};
impl V {
    pub fn iterator(state: I) -> V {
        V::new(Obj::Iter(Box::new(IterCell::new(state))))
    }
}
// The fast cursor must also represent the exclusive bound after its
// last step. This matters when rebuilding a partially consumed range.
fn small_range(start: i64, stop: i64, step: i64) -> bool {
    let distance = if step > 0 {
        stop as i128 - start as i128
    } else {
        start as i128 - stop as i128
    };
    let width = (step as i128).abs();
    let size = (distance.max(0) + width - 1) / width;
    size <= i64::MAX as i128 && i64::try_from(start as i128 + size * step as i128).is_ok()
}
impl Vm {
    pub fn reverse_storage(&self, obj: &V) -> Py {
        // Build the final cursor before assigning its native iterator type.
        // Built-in descriptors bypass overrides of __iter__ and __len__.
        let (source, view, ordered) = match obj.storage().obj() {
            Some(Obj::List(values)) => {
                return Ok(V::iterator(I::Sequence {
                    source: obj.clone(),
                    pos: values.borrow().len(),
                    reverse: true,
                }));
            }
            Some(Obj::Dict(_, _)) => (obj, View::Keys, false),
            Some(Obj::View(mapping, view, ordered)) => (mapping, *view, *ordered),
            _ => {
                return Err(ty(format!(
                    "'{}' object is not reversible",
                    obj.type_name()
                )));
            }
        };
        let map = source.storage().map()?;
        Ok(V::iterator(I::Mapping {
            ordered_epoch: ordered.then(|| map.epoch.get()),
            reverse: true,
            source: source.clone(),
            pos: map.extent.get(),
            size: map.len(),
            remaining: map.len(),
            view,
        }))
    }

    pub fn base_iterator(&mut self, obj: &V) -> Py {
        if matches!(obj.storage().obj(), Some(Obj::Future(_))) {
            return self.future_iterator(obj);
        }
        // Keep the subclass alive up to exhaustion, even though the cursor
        // reads built-in storage without calling an overridden __getitem__.
        if matches!(
            obj.storage().obj(),
            Some(Obj::List(_) | Obj::Tuple(_) | Obj::Str(_) | Obj::Bytes(_) | Obj::ByteArray(_))
        ) {
            return Ok(V::iterator(I::Sequence {
                source: obj.clone(),
                pos: 0,
                reverse: false,
            }));
        }
        if let Some(Obj::Set(m, _) | Obj::Dict(m, _)) = obj.storage().obj() {
            return Ok(V::iterator(I::Mapping {
                ordered_epoch: None,
                source: obj.clone(),
                pos: 0,
                size: m.len(),
                remaining: m.len(),
                view: View::Keys,
                reverse: false,
            }));
        }
        self.iter(obj.storage())
    }
    pub fn iter(&mut self, x: &V) -> Py {
        if let Some(target) = x.proxy_value()? {
            return self.iter(&target);
        }
        let state = match x.obj() {
            Some(Obj::FrameLocals(env)) => return self.iter(&self.locals_snapshot(env.as_env())?),
            Some(Obj::Proxy(d)) => return self.iter(d),
            Some(Obj::Record { kind, .. })
                if matches!(kind.as_str(), "TypeVarTuple" | "TypeAliasType") =>
            {
                let typing = self.import("typing")?;
                let form = self.get_attr(&typing, "Unpack")?;
                let unpack = self.get_item(&form, x)?;
                return self.iter(&V::tuple(vec![unpack]));
            }
            Some(Obj::Record { kind, .. }) if kind == "GenericAlias" => I::Sequence {
                source: x.clone(),
                pos: 0,
                reverse: false,
            },
            Some(Obj::Record { kind, .. }) if kind == "Template" => {
                let mut it = IterCell::new(I::Sequence {
                    source: V::tuple(x.template_parts()?),
                    pos: 0,
                    reverse: false,
                });
                it.kind = "TemplateIter";
                return Ok(V::new(Obj::Iter(Box::new(it))));
            }
            Some(Obj::Future(_)) => return self.future_iterator(x),
            Some(Obj::Await(a)) if a.borrow().kind() != "coroutine" => return Ok(x.clone()),
            Some(Obj::Iter(_) | Obj::File(_)) => return Ok(x.clone()),
            Some(Obj::Generator(g)) if !g.coroutine && !g.asynchronous => return Ok(x.clone()),
            Some(
                Obj::List(_)
                | Obj::Tuple(_)
                | Obj::Str(_)
                | Obj::Bytes(_)
                | Obj::ByteArray(_)
                | Obj::Memory(_),
            ) => I::Sequence {
                source: x.clone(),
                pos: 0,
                reverse: false,
            },
            Some(Obj::Range(range)) => {
                let [start, stop, step] = range.as_ref();
                match (start.to_i64(), stop.to_i64(), step.to_i64()) {
                    (Some(next), Some(stop), Some(step)) if small_range(next, stop, step) => {
                        I::SmallRange { next, stop, step }
                    }
                    _ => I::Range {
                        next: start.clone(),
                        stop: stop.clone(),
                        step: step.clone(),
                    },
                }
            }
            Some(Obj::Dict(m, _) | Obj::Set(m, _)) => I::Mapping {
                ordered_epoch: None,
                reverse: false,
                source: x.clone(),
                pos: 0,
                size: m.len(),
                remaining: m.len(),
                view: View::Keys,
            },
            Some(Obj::View(d, view, ordered)) => I::Mapping {
                ordered_epoch: ordered.then(|| d.map().unwrap().epoch.get()),
                reverse: false,
                source: d.clone(),
                pos: 0,
                size: d.map()?.len(),
                remaining: d.map()?.len(),
                view: *view,
            },
            Some(Obj::Instance { .. } | Obj::Class(_) | Obj::Exception(_)) => {
                if let Some(m) = self.special(x, "__iter__")? {
                    if m.is_none() {
                        return Err(ty(format!("'{}' object is not iterable", x.type_name())));
                    }
                    let v = self.call0(&m)?;
                    if let Some(obj) = v.proxy_value()?
                        && !self.is_iterator(&obj)?
                    {
                        return Err(ty("Weakref proxy referenced a non-iterator"));
                    }
                    if !self.is_iterator(&v)? {
                        return Err(ty(format!(
                            "iter() returned non-iterator of type '{}'",
                            v.type_name()
                        )));
                    }
                    return Ok(v);
                } else if x.payload().is_some() {
                    return self.base_iterator(x);
                } else if self.special(x, "__getitem__")?.is_some() {
                    I::Sequence {
                        source: x.clone(),
                        pos: 0,
                        reverse: false,
                    }
                } else {
                    return Err(ty(format!("'{}' object is not iterable", x.type_name())));
                }
            }
            _ => return Err(ty(format!("'{}' object is not iterable", x.type_name()))),
        };
        Ok(V::iterator(state))
    }
    pub(crate) fn is_iterator(&mut self, x: &V) -> Py<bool> {
        Ok(matches!(x.obj(), Some(Obj::Iter(_) | Obj::File(_)))
            || self.special(x, "__next__")?.is_some())
    }
    pub fn iterator_hint(&mut self, it: &V) -> Py {
        let Some(Obj::Iter(state)) = it.obj() else {
            return Err(ty("expected an iterator"));
        };
        // Drop the state borrow before a user-defined sequence can call
        // __len__ or advance the very iterator asking for this estimate.
        let state = state.borrow().clone();
        let length = match state {
            I::Done => 0,
            I::Repeat(_, Some(n)) => n,
            I::Repeat(_, None) => return Err(ty("len() of unsized object")),
            I::Range { next, stop, step } => {
                return Ok(V::big(sequence::range_len(&next, &stop, &step)));
            }
            I::SmallRange { next, stop, step } => {
                return Ok(V::big(sequence::range_len(
                    &next.into(),
                    &stop.into(),
                    &step.into(),
                )));
            }
            I::Mapping {
                source,
                size,
                remaining,
                ..
            } => {
                if size == source.storage().map()?.len() {
                    remaining
                } else {
                    0
                }
            }
            I::Sequence {
                source,
                pos,
                reverse,
            } => {
                if matches!(source.obj(),Some(Obj::Record{kind,..}) if kind=="GenericAlias") {
                    usize::from(pos == 0)
                } else if reverse {
                    if pos <= self.length(&source)? { pos } else { 0 }
                } else if let Some(s) = source.text() {
                    pytext::len(s.get(pos..).unwrap_or(""))
                } else {
                    self.length(&source)?.saturating_sub(pos)
                }
            }
            _ => return Ok(V::NOT_IMPL),
        };
        Ok(V::int(length as i64))
    }
    pub fn size_hint(&mut self, x: &V) -> Py<usize> {
        match self.length(x) {
            Ok(n) => return Ok(n),
            Err(e) if e.is_err("TypeError") => {}
            Err(e) => return Err(e),
        }
        let Some(hint) = self.special(x, "__length_hint__")? else {
            return Ok(0);
        };
        let value = match self.call0(&hint) {
            Err(e) if e.is_err("TypeError") => return Ok(0),
            other => other?,
        };
        if value.identical(&V::NOT_IMPL) {
            return Ok(0);
        }
        if !value.storage().is_int() {
            return Err(ty("__length_hint__ must be an integer"));
        }
        let n = value.as_i64()?;
        if n < 0 {
            return Err(value_error("__length_hint__() should return >= 0"));
        }
        Ok(n as usize)
    }
    pub fn collect_sequence(&mut self, x: &V) -> Py<Vec<V>> {
        if !x.is_user() && !matches!(x.obj(), Some(Obj::Iter(_))) {
            return self.collect_iter(x);
        }
        let iter = self.iter(x)?;
        let n = self.size_hint(x)?;
        let mut items = Vec::with_capacity(n.min(65536));
        while let Some(v) = self.next(&iter)? {
            items.push(v);
        }
        Ok(items)
    }
    pub fn collect_iter(&mut self, x: &V) -> Py<Vec<V>> {
        match x.obj() {
            Some(Obj::List(xs)) => return Ok(xs.borrow().clone()),
            Some(Obj::Tuple(xs)) => return Ok(xs.to_vec()),
            Some(Obj::Str(s)) => return Ok(pytext::units(s).map(V::str).collect()),
            _ => {}
        }
        let it = self.iter(x)?;
        let mut items = vec![];
        while let Some(v) = self.next(&it)? {
            items.push(v);
        }
        Ok(items)
    }
    pub fn next_raw(&mut self, it: &V) -> Py {
        if let Some(target) = it.proxy_value()? {
            return self.next_raw(&target);
        }
        match it.obj() {
            Some(Obj::Generator(g)) if !g.coroutine && !g.asynchronous => self.resume(it, ok()),
            Some(Obj::Await(a)) if a.borrow().kind() != "coroutine" => self.poll_await(it, ok()),
            Some(Obj::File(_)) => {
                let v = self.file_method(it, "readline", &[], &Kw::new())?;
                if self.truth(&v)? {
                    Ok(v)
                } else {
                    Err(stop(V::NONE))
                }
            }
            Some(Obj::Iter(cell)) => {
                if cell.kind == "callable_iterator" {
                    // Reentrant next() must see the callable and may permanently
                    // exhaust it before the outer call returns a value.
                    let I::Call(fun, sentinel) = cell.borrow().clone() else {
                        return Err(stop(V::NONE));
                    };
                    let item = match self.call0(&fun) {
                        Err(e) if e.is_err("StopIteration") => {
                            cell.replace(I::Done);
                            return Err(e);
                        }
                        other => other?,
                    };
                    if matches!(*cell.borrow(), I::Done) || self.same_or_equal(&sentinel, &item)? {
                        cell.replace(I::Done);
                        return Err(stop(V::NONE));
                    }
                    return Ok(item);
                }
                if matches!(cell.kind, "_tee" | "pairwise" | "groupby" | "_grouper") {
                    return self.shared_step(it, cell)?.ok_or_else(|| stop(V::NONE));
                }
                if matches!(cell.kind, "zip" | "map" | "filter") {
                    // These wrappers store state in their child iterators.
                    // A callback may recursively advance the outer iterator.
                    let mut cursors = cell.borrow().clone();
                    return self.step(&mut cursors)?.ok_or_else(|| stop(V::NONE));
                }
                let mut state = cell.replace(I::Done);
                let value = self.step(&mut state);
                if !matches!(&value, Ok(None))
                    || matches!(
                        state,
                        I::Graphemes(..)
                            | I::Range { .. }
                            | I::SmallRange { .. }
                            | I::Enumerate(..)
                            | I::Repeat(..)
                    )
                {
                    cell.replace(state);
                }
                value?.ok_or_else(|| stop(V::NONE))
            }
            _ if it.is_user()
                && let Some(f) = self.special(it, "__next__")? =>
            {
                self.call0(&f)
            }
            _ => Err(ty(format!(
                "'{}' object is not an iterator",
                it.type_name()
            ))),
        }
    }
    pub fn next(&mut self, it: &V) -> Py<Option<V>> {
        if let Some(target) = it.proxy_value()? {
            return self.next(&target);
        }
        match self.next_raw(it) {
            Ok(x) => Ok(Some(x)),
            Err(e) if e.is_err("StopIteration") => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn iterator_row(&mut self, name: &str, iterators: &[V], strict: bool) -> Py<Option<Vec<V>>> {
        if iterators.is_empty() {
            return Ok(None);
        }
        let mut row = Vec::with_capacity(iterators.len());
        let mismatch = |i: usize, relation: &str| {
            let prior = if i == 1 {
                "argument 1".into()
            } else {
                format!("arguments 1-{i}")
            };
            value_error(format!(
                "{name}() argument {} is {relation} than {prior}",
                i + 1
            ))
        };
        for (i, it) in iterators.iter().enumerate() {
            if let Some(v) = self.next(it)? {
                row.push(v);
                continue;
            }
            if strict {
                if i > 0 {
                    return Err(mismatch(i, "shorter"));
                }
                for (j, tail) in iterators.iter().enumerate().skip(1) {
                    if self.next(tail)?.is_some() {
                        return Err(mismatch(j, "longer"));
                    }
                }
            }
            return Ok(None);
        }
        Ok(Some(row))
    }
    fn step(&mut self, state: &mut I) -> Py<Option<V>> {
        Ok(match state {
            I::Format(s, pos, field) => fields::step(s, pos, *field)?,
            I::Matches(cursor) => cursor.next_match()?,
            I::Graphemes(it, offset, source) => it.next().map(|s| {
                let attrs = V::dict();
                let start = *offset + s.start;
                let end = *offset + s.end;
                attrs.put("start", V::int(start as i64));
                attrs.put("end", V::int(end as i64));
                attrs.put("_display", V::str(format!("<Segment {start}:{end}>")));
                attrs.put("_text", V::str(s.text));
                attrs.put("_source", source.clone());
                V::new(Obj::Record {
                    kind: "Segment".into(),
                    attrs,
                })
            }),
            I::SmallRange { next, stop, step } => {
                if (*step > 0 && *next >= *stop) || (*step < 0 && *next <= *stop) {
                    return Ok(None);
                }
                let value = V::int(*next);
                // Both bounds fit i64. A step outside that domain is always past the stop.
                *next = next.checked_add(*step).unwrap_or(*stop);
                Some(value)
            }
            I::Range { next, stop, step } => {
                if (step.is_positive() && *next >= *stop) || (step.is_negative() && *next <= *stop)
                {
                    return Ok(None);
                }
                let v = V::big(next.clone());
                *next += &*step;
                Some(v)
            }
            I::Sequence {
                source,
                pos,
                reverse,
            } => {
                let idx = if *reverse {
                    if *pos == 0 {
                        return Ok(None);
                    }
                    *pos -= 1;
                    *pos
                } else {
                    *pos
                };
                let v = match source.storage().obj() {
                    Some(Obj::Record { kind, attrs }) if kind == "GenericAlias" => {
                        let data = attrs.copy_namespace()?;
                        data.put("__unpacked__", V::TRUE);
                        *source = V::tuple(vec![]);
                        Some(V::new(Obj::Record {
                            kind: "GenericAlias".into(),
                            attrs: data,
                        }))
                    }
                    Some(Obj::List(l)) => l.borrow().get(idx).cloned(),
                    Some(Obj::Tuple(t)) => t.get(idx).cloned(),
                    Some(Obj::Bytes(b)) => b.get(idx).map(|n| V::int(*n as i64)),
                    Some(Obj::ByteArray(b)) if !*reverse => {
                        b.borrow().get(idx).map(|n| V::int(*n as i64))
                    }
                    Some(Obj::Str(s)) if !*reverse => {
                        let Some(ch) = s.get(idx..).and_then(|r| pytext::units(r).next()) else {
                            return Ok(None);
                        };
                        *pos += ch.len();
                        return Ok(Some(V::str(ch)));
                    }
                    _ => match self.get_item(source, &V::int(idx as i64)) {
                        Ok(v) => Some(v),
                        Err(e) if e.is_err("IndexError") || e.is_err("StopIteration") => None,
                        Err(e) => return Err(e),
                    },
                };
                if !*reverse {
                    *pos += 1;
                }
                v
            }
            I::Mapping {
                source,
                pos,
                size,
                remaining,
                view,
                reverse,
                ordered_epoch,
            } => {
                let source = source.storage();
                let map = source.map()?;
                if ordered_epoch.is_some_and(|epoch| epoch != map.epoch.get()) {
                    return Err(err("RuntimeError", "OrderedDict mutated during iteration"));
                }
                if *size != map.len() {
                    *size = usize::MAX;
                    return Err(err(
                        "RuntimeError",
                        if source.is_set() {
                            "Set changed size during iteration"
                        } else {
                            "dictionary changed size during iteration"
                        },
                    ));
                }
                let Some(idx) = map.cursor_index(pos, *reverse) else {
                    return Ok(None);
                };
                if *remaining == 0 && !source.is_set() {
                    *pos = if *reverse { 0 } else { map.extent.get() };
                    return Err(err(
                        "RuntimeError",
                        "dictionary keys changed during iteration",
                    ));
                }
                *remaining = remaining.saturating_sub(1);
                if ordered_epoch.is_some() && map.custom.get() && !matches!(view, View::Keys) {
                    let Some((k, _)) = map.pairs.borrow().get_index(idx).map(|(_, p)| p.clone())
                    else {
                        return Ok(None);
                    };
                    let v = self.lookup(source, &k)?.ok_or_else(|| self.key_error(&k))?;
                    return Ok(Some(if matches!(view, View::Values) {
                        v
                    } else {
                        V::tuple(vec![k, v])
                    }));
                }
                let pairs = map.pairs.borrow();
                let Some((_, (k, v))) = pairs.get_index(idx) else {
                    return Ok(None);
                };
                Some(match view {
                    View::Keys => k.clone(),
                    View::Values => v.clone(),
                    View::Items => V::tuple(vec![k.clone(), v.clone()]),
                })
            }
            I::Enumerate(it, count) => {
                let Some(value) = self.next(it)? else {
                    return Ok(None);
                };
                let key = V::big(count.clone());
                *count += 1;
                Some(V::tuple(vec![key, value]))
            }
            I::Map(f, its, strict) => {
                let Some(args) = self.iterator_row("map", its, *strict)? else {
                    return Ok(None);
                };
                Some(self.call(f, &args, &Kw::new())?)
            }
            I::Filter(f, it) => loop {
                let Some(x) = self.next(it)? else {
                    return Ok(None);
                };
                let test = if f.is_none() {
                    x.clone()
                } else {
                    self.call1(f, &x)?
                };
                if self.truth(&test)? {
                    break Some(x);
                }
            },
            I::Zip(its, strict) => self.iterator_row("zip", its, *strict)?.map(V::tuple),
            I::Call(..) => unreachable!("handled before detaching iterator state"),
            I::Count(n, step) => {
                let v = n.clone();
                *n = self.binary("+", n, step)?;
                Some(v)
            }
            I::Repeat(v, n) => {
                if let Some(left) = n {
                    if *left == 0 {
                        return Ok(None);
                    }
                    *left -= 1;
                }
                Some(v.clone())
            }
            I::Tool(tool) => self.tool_step(tool)?,
            I::Done => None,
        })
    }
}
pub fn stop(v: V) -> V {
    Fault::make(
        "StopIteration",
        V::NONE,
        if v.is_none() { vec![] } else { vec![v] },
    )
}
