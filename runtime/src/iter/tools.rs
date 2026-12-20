//! Native cursors. Constructors eagerly validate and acquire input iterators.
//! Advancing a cursor is lazy, including the outer input to chain.from_iterable.
use super::*;
mod pools;
mod shared;
use Tool::*;
use pools::Pools;
use shared::History;

pub const TOOL_TYPES: &[&str] = &[
    "accumulate",
    "batched",
    "chain",
    "combinations",
    "combinations_with_replacement",
    "compress",
    "count",
    "cycle",
    "dropwhile",
    "filterfalse",
    "groupby",
    "islice",
    "pairwise",
    "permutations",
    "product",
    "repeat",
    "starmap",
    "takewhile",
    "zip_longest",
    "_grouper",
    "_tee",
    "_tee_dataobject",
];

#[derive(Clone)]
pub enum Tool {
    Chain {
        outer: V,
        active: Option<V>,
    },
    Slice {
        source: V,
        pos: usize,
        next: usize,
        stop: usize,
        step: usize,
    },
    Accumulate {
        source: V,
        func: V,
        initial: Option<V>,
        total: Option<V>,
    },
    Batch {
        source: V,
        n: usize,
        strict: bool,
    },
    Compress(V, V),
    Apply {
        kind: &'static str,
        func: V,
        source: V,
        started: bool,
    },
    Cycle {
        source: Option<V>,
        saved: Vec<V>,
        index: usize,
    },
    Longest {
        inputs: Vec<Option<V>>,
        fill: V,
        live: usize,
    },
    Pool(Pools),
    Pair {
        source: V,
        previous: Option<V>,
    },
    By {
        source: V,
        func: V,
        look: Option<(V, V)>,
        target: Option<V>,
        generation: u64,
    },
    Group {
        parent: V,
        generation: u64,
    },
    Tee {
        hub: V,
        pos: Rc<Cell<usize>>,
    },
    Buffer(History),
}

impl Tool {
    fn cursor(self) -> V {
        V::iterator(I::Tool(Box::new(self)))
    }
    pub fn name(&self) -> &'static str {
        match self {
            Chain { .. } => "chain",
            Slice { .. } => "islice",
            Accumulate { .. } => "accumulate",
            Batch { .. } => "batched",
            Compress(..) => "compress",
            Cycle { .. } => "cycle",
            Longest { .. } => "zip_longest",
            Apply { kind, .. } => kind,
            Pool(p) => p.name,
            Pair { .. } => "pairwise",
            By { .. } => "groupby",
            Group { .. } => "_grouper",
            Tee { .. } => "_tee",
            Buffer(_) => "_tee_dataobject",
        }
    }
    pub fn visit(&self, f: &mut impl FnMut(&V)) {
        match self {
            Chain { outer, active } => {
                f(outer);
                active.iter().for_each(f)
            }
            Slice { source, .. } | Batch { source, .. } => f(source),
            Accumulate {
                source,
                func,
                initial,
                total,
            } => {
                f(source);
                f(func);
                initial.iter().chain(total).for_each(f)
            }
            Compress(a, b)
            | Apply {
                func: a, source: b, ..
            } => {
                f(a);
                f(b)
            }
            Cycle { source, saved, .. } => source.iter().chain(saved).for_each(f),
            Longest { inputs, fill, .. } => {
                f(fill);
                inputs.iter().flatten().for_each(f)
            }
            Pool(p) => p.visit(f),
            Pair { source, previous } => {
                f(source);
                previous.iter().for_each(f)
            }
            By {
                source,
                func,
                look,
                target,
                ..
            } => {
                f(source);
                f(func);
                if let Some((k, v)) = look {
                    f(k);
                    f(v)
                }
                target.iter().for_each(f)
            }
            Group { parent, .. } => f(parent),
            Tee { hub, .. } => f(hub),
            Buffer(data) => data.visit(f),
        }
    }
}
fn memory() -> V {
    err("MemoryError", "unable to allocate iterator state")
}

impl Vm {
    pub fn chain_from_iterable(&mut self, args: &[V], kw: &Kw) -> Py {
        no_kw("chain.from_iterable", kw)?;
        arity("chain.from_iterable", args, 2, 2)?;
        let cls = &args[0];
        let base = &self.classes["chain"];
        if !self.subtype(cls, base) {
            return Err(ty("expected chain subclass"));
        }
        let exact = cls.identical(base);
        let value = Chain {
            outer: self.iter(&args[1])?,
            active: None,
        }
        .cursor();
        if exact {
            Ok(value)
        } else {
            self.allocate_with_payload(cls, value)
        }
    }
    fn slice_arg(&mut self, v: &V, default: usize) -> Py<usize> {
        if v.is_none() {
            return Ok(default);
        }
        match self.index(v) {
            Ok(i) if i >= 0 => Ok(i as usize),
            Err(e) if !e.is_err("TypeError") && !e.is_err("OverflowError") => Err(e),
            _ => Err(value_error(
                "Indices for islice() must be None or an integer: 0 <= x <= sys.maxsize.",
            )),
        }
    }
    fn count_number(&self, v: &V) -> bool {
        v.storage().is_num()
            || matches!(v.storage().obj(), Some(Obj::Complex(..)))
            || (v.is_user()
                && self.type_of(v).is_ok_and(|cls| {
                    ["__int__", "__float__", "__index__"]
                        .iter()
                        .any(|n| self.class_lookup(&cls, n).is_some())
                }))
    }
    pub fn make_tool(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        Ok(match n {
            "count" => {
                let [start, step] = named(n, args, kw, ["start", "step"], 0)?;
                let start = start.cloned().unwrap_or_else(|| V::int(0));
                let step = step.cloned().unwrap_or_else(|| V::int(1));
                if !self.count_number(&start) || !self.count_number(&step) {
                    return Err(ty("a number is required"));
                }
                return Ok(V::iterator(I::Count(start, step)));
            }
            "repeat" => {
                let [obj, times] = named(n, args, kw, ["object", "times"], 1)?;
                let times = times
                    .map(|x| self.index(x))
                    .transpose()?
                    .map(|v| v.max(0) as usize);
                return Ok(V::iterator(I::Repeat(obj.unwrap().clone(), times)));
            }
            "chain" => {
                no_kw(n, kw)?;
                Chain {
                    outer: self.iter(&V::tuple(args.to_vec()))?,
                    active: None,
                }
            }
            "islice" => {
                arity(n, args, 2, 4)?;
                no_kw(n, kw)?;
                let (start, stop, step) = match args {
                    [_, b] => (&V::NONE, b, &V::NONE),
                    [_, a, b] => (a, b, &V::NONE),
                    [_, a, b, c] => (a, b, c),
                    _ => unreachable!(),
                };
                let next = self.slice_arg(start, 0)?;
                let stop = self.slice_arg(stop, usize::MAX)?;
                let step = self.slice_arg(step, 1)?;
                if step == 0 {
                    return Err(value_error(
                        "Step for islice() must be a positive integer or None.",
                    ));
                }
                Slice {
                    source: self.iter(&args[0])?,
                    pos: 0,
                    next,
                    stop,
                    step,
                }
            }
            "accumulate" => {
                arity(n, args, 0, 2)?;
                let [source, func, initial] =
                    named(n, args, kw, ["iterable", "func", "initial"], 1)?;
                Accumulate {
                    source: self.iter(source.unwrap())?,
                    func: func.cloned().unwrap_or_default(),
                    initial: initial.filter(|v| !v.is_none()).cloned(),
                    total: None,
                }
            }
            "batched" => {
                arity(n, args, 0, 2)?;
                let [source, size, strict] = named(n, args, kw, ["iterable", "n", "strict"], 2)?;
                let n = self.index(size.unwrap())?;
                if n <= 0 {
                    return Err(value_error("n must be at least one"));
                }
                let strict = strict.map(|s| self.truth(s)).transpose()?.unwrap_or(false);
                Batch {
                    source: self.iter(source.unwrap())?,
                    n: n as usize,
                    strict,
                }
            }
            "compress" => {
                let [data, selectors] = named(n, args, kw, ["data", "selectors"], 2)?;
                Compress(self.iter(data.unwrap())?, self.iter(selectors.unwrap())?)
            }
            "cycle" | "pairwise" | "_tee" => {
                no_kw(n, kw)?;
                arity(n, args, 1, 1)?;
                let source = self.iter(&args[0])?;
                match n {
                    "pairwise" => Pair {
                        source,
                        previous: None,
                    },
                    "cycle" => Cycle {
                        source: Some(source),
                        saved: vec![],
                        index: 0,
                    },
                    _ => return self.tee_copy(&source),
                }
            }
            "takewhile" | "dropwhile" | "starmap" | "filterfalse" => {
                no_kw(n, kw)?;
                arity(n, args, 2, 2)?;
                let kind = *TOOL_TYPES.iter().find(|&&name| name == n).unwrap();
                Apply {
                    kind,
                    source: self.iter(&args[1])?,
                    func: args[0].clone(),
                    started: false,
                }
            }
            "zip_longest" => {
                keywords(n, kw, &["fillvalue"])?;
                let mut inputs = Vec::with_capacity(args.len());
                for arg in args {
                    inputs.push(Some(self.iter(arg)?))
                }
                Longest {
                    inputs,
                    fill: kw.get("fillvalue").cloned().unwrap_or_default(),
                    live: args.len(),
                }
            }
            "groupby" => {
                let [src, key] = named(n, args, kw, ["iterable", "key"], 1)?;
                By {
                    source: self.iter(src.unwrap())?,
                    func: key.cloned().unwrap_or_default(),
                    look: None,
                    target: None,
                    generation: 0,
                }
            }
            "product" | "permutations" | "combinations" | "combinations_with_replacement" => {
                Pool(self.make_pools(n, args, kw)?)
            }
            _ => return Err(ty(format!("cannot create '{n}' instances"))),
        }
        .cursor())
    }
    pub(super) fn tool_step(&mut self, state: &mut Tool) -> Py<Option<V>> {
        Ok(match state {
            Chain { outer, active } => loop {
                if outer.is_none() {
                    break None;
                }
                if let Some(current) = active {
                    if let Some(item) = self.next(current)? {
                        break Some(item);
                    }
                    *active = None;
                }
                let Some(v) = self.next(outer)? else {
                    break None;
                };
                match self.iter(&v) {
                    Ok(it) => *active = Some(it),
                    Err(e) => {
                        *outer = V::NONE;
                        return Err(e);
                    }
                }
            },
            Slice {
                source,
                pos,
                next,
                step,
                stop,
            } => {
                while *pos < *next {
                    if self.next(source)?.is_none() {
                        return Ok(None);
                    }
                    *pos += 1;
                }
                if *pos >= *stop {
                    return Ok(None);
                }
                let item = self.next(source)?;
                *pos += 1;
                *next = next.saturating_add(*step).min(*stop);
                item
            }
            Accumulate {
                source,
                func,
                initial,
                total,
            } => {
                let value = if let Some(v) = initial.take() {
                    v
                } else {
                    let Some(v) = self.next(source)? else {
                        return Ok(None);
                    };
                    if let Some(prev) = total {
                        if func.is_none() {
                            self.binary("+", prev, &v)?
                        } else {
                            self.call(func, &[prev.clone(), v], &Kw::new())?
                        }
                    } else {
                        v
                    }
                };
                *total = Some(value.clone());
                Some(value)
            }
            Batch { source, n, strict } => {
                let mut group = Vec::new();
                group.py_reserve_exact(*n).map_err(|_| memory())?;
                while group.len() < *n {
                    match self.next(source)? {
                        Some(v) => group.push(v),
                        None if group.is_empty() => return Ok(None),
                        None if *strict => return Err(value_error("batched(): incomplete batch")),
                        None => break,
                    }
                }
                Some(V::tuple(group))
            }
            Compress(source, selectors) => loop {
                let Some(item) = self.next(source)? else {
                    break None;
                };
                let Some(test) = self.next(selectors)? else {
                    break None;
                };
                if self.truth(&test)? {
                    break Some(item);
                }
            },
            Apply {
                kind,
                source,
                func,
                started,
            } => loop {
                let Some(item) = self.next(source)? else {
                    break None;
                };
                if *kind == "starmap" {
                    let args = self.collect_iter(&item)?;
                    break Some(self.call(func, &args, &Kw::new())?);
                }
                if *started {
                    break Some(item);
                }
                let test = if *kind == "filterfalse" && func.is_none() {
                    item.clone()
                } else {
                    self.call1(func, &item)?
                };
                let yes = self.truth(&test)?;
                if *kind == "takewhile" {
                    break yes.then_some(item);
                }
                if !yes {
                    *started = *kind == "dropwhile";
                    break Some(item);
                }
            },
            Cycle {
                source,
                saved,
                index,
            } => {
                if let Some(it) = source {
                    if let Some(v) = self.next(it)? {
                        saved.try_reserve(1).map_err(|_| memory())?;
                        saved.push(v.clone());
                        return Ok(Some(v));
                    }
                    *source = None
                }
                if saved.is_empty() {
                    None
                } else {
                    let item = saved[*index].clone();
                    *index = (*index + 1) % saved.len();
                    Some(item)
                }
            }
            Longest { inputs, fill, live } => {
                if *live == 0 {
                    return Ok(None);
                }
                let mut row = Vec::with_capacity(inputs.len());
                for it in inputs {
                    if let Some(source) = it {
                        match self.next(source) {
                            Ok(Some(value)) => {
                                row.push(value);
                                continue;
                            }
                            Ok(None) => {
                                *it = None;
                                *live -= 1;
                                if *live == 0 {
                                    return Ok(None);
                                }
                            }
                            Err(e) => {
                                *live = 0;
                                return Err(e);
                            }
                        }
                    }
                    row.push(fill.clone())
                }
                Some(V::tuple(row))
            }
            Pool(p) => p.advance(),
            _ => unreachable!("shared cursor advanced by shared_step"),
        })
    }
}
