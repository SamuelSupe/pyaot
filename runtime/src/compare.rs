use super::*;

fn integer_float(a: &BigInt, b: f64) -> Option<Ordering> {
    if b.is_nan() {
        return None;
    }
    if b.is_infinite() {
        return Some(if b.is_sign_positive() {
            Ordering::Less
        } else {
            Ordering::Greater
        });
    }
    let trunc = BigInt::from_f64(b)?;
    Some(
        a.cmp(&trunc)
            .then_with(|| 0f64.partial_cmp(&b.fract()).unwrap()),
    )
}
fn number_order(a: &V, b: &V) -> Option<Ordering> {
    match (a.integer(), b.integer()) {
        (Some(x), Some(y)) => Some(x.cmp(&y)),
        (Some(x), _) => integer_float(&x, b.as_f64().ok()?),
        (_, Some(y)) => integer_float(&y, a.as_f64().ok()?).map(Ordering::reverse),
        _ => a.as_f64().ok()?.partial_cmp(&b.as_f64().ok()?),
    }
}
fn ordered(op: &str, order: Option<Ordering>) -> bool {
    match op {
        "==" => order == Some(Ordering::Equal),
        "!=" => order != Some(Ordering::Equal),
        "<" => order == Some(Ordering::Less),
        ">" => order == Some(Ordering::Greater),
        "<=" => order.is_some_and(|x| x.is_le()),
        ">=" => order.is_some_and(|x| x.is_ge()),
        _ => false,
    }
}
impl Vm {
    pub fn truth(&mut self, x: &V) -> Py<bool> {
        if let Some(target) = x.proxy_value()? {
            return self.truth(&target);
        }
        if x.is_none() {
            return Ok(false);
        }
        if let Some(i) = x.small() {
            return Ok(i != 0);
        }
        Ok(match x.obj() {
            Some(Obj::Str(s)) => !s.is_empty(),
            Some(Obj::Bytes(b)) => !b.is_empty(),
            Some(Obj::ByteArray(a)) => !a.borrow().is_empty(),
            Some(Obj::Memory(m)) => m.len()? != 0,
            Some(Obj::Float(n)) => *n != 0.0,
            Some(Obj::Complex(x, y)) => *x != 0.0 || *y != 0.0,
            Some(Obj::Tuple(a)) => !a.is_empty(),
            Some(Obj::List(a)) => !a.borrow().is_empty(),
            Some(Obj::Dict(d, _) | Obj::Set(d, _)) => d.len() != 0,
            Some(Obj::View(d, _, _)) => d.map()?.len() != 0,
            Some(Obj::Range(range)) => {
                let [a, b, s] = range.as_ref();
                if s.is_positive() { a < b } else { a > b }
            }
            Some(Obj::FrameLocals(env)) => {
                return Ok(self.locals_snapshot(env.as_env())?.map()?.len() != 0);
            }
            Some(Obj::Proxy(d)) => return self.truth(d),
            Some(Obj::Instance { .. } | Obj::Class(_) | Obj::Exception(_)) => {
                if let Some(m) = self.optional_special(x, "__bool__")? {
                    let v = self.call0(&m)?;
                    if v.type_name() != "bool" {
                        return Err(ty(format!(
                            "__bool__ should return bool, returned {}",
                            v.type_name()
                        )));
                    }
                    v.identical(&V::TRUE)
                } else if self.special(x, "__len__")?.is_some() {
                    self.length(x)? != 0
                } else if let Some(data) = x.payload() {
                    self.truth(data)?
                } else {
                    true
                }
            }
            None if x.identical(&V::NOT_IMPL) => {
                return Err(ty("NotImplemented should not be used in a boolean context"));
            }
            _ => true,
        })
    }
    pub fn equal(&mut self, a: &V, b: &V) -> Py<bool> {
        let v = self.compare("==", a, b)?;
        self.truth(&v)
    }
    pub fn same_or_equal(&mut self, a: &V, b: &V) -> Py<bool> {
        if a.identical(b) {
            Ok(true)
        } else {
            self.equal(a, b)
        }
    }
    pub fn less(&mut self, a: &V, b: &V) -> Py<bool> {
        let x = self.compare("<", a, b)?;
        self.truth(&x)
    }
    pub fn compare(&mut self, op: &str, a: &V, b: &V) -> Py {
        if op == "is" || op == "is not" {
            return Ok(V::bool(a.identical(b) == (op == "is")));
        }
        if op == "in" || op == "not in" {
            return Ok(V::bool(self.contains(b, a)? == (op == "in")));
        }
        if let Some(x) = a.proxy_value()? {
            return self.compare(op, &x, b);
        }
        if let Some(x) = b.proxy_value()? {
            return self.compare(op, a, &x);
        }
        if let Some(Obj::FrameLocals(env)) = a.obj() {
            return self.compare(op, &self.locals_snapshot(env.as_env())?, b);
        }
        if let Some(Obj::FrameLocals(env)) = b.obj() {
            return self.compare(op, a, &self.locals_snapshot(env.as_env())?);
        }
        if matches!(a.obj(), Some(Obj::Proxy(_))) || matches!(b.obj(), Some(Obj::Proxy(_))) {
            return self.proxy_compare(op, a, b);
        }
        if let (Some(Obj::Record { kind: ka, attrs: x }), Some(Obj::Record { kind: kb, attrs: y })) =
            (a.obj(), b.obj())
            && ka == "KeyWrapper"
            && ka == kb
        {
            let result = self.call(
                &x.attr("_cmp").unwrap(),
                &[x.attr("obj").unwrap(), y.attr("obj").unwrap()],
                &Kw::new(),
            )?;
            return self.compare(op, &result, &V::int(0));
        }
        if a.is_num() && b.is_num() {
            return Ok(V::bool(ordered(op, number_order(a, b))));
        }
        let equality = op == "==" || op == "!=";
        if equality && let (Some(Obj::WeakRef(x)), Some(Obj::WeakRef(y))) = (a.obj(), b.obj()) {
            return match (x.upgrade(), y.upgrade()) {
                (Some(x), Some(y)) => self.compare(op, &x, &y),
                _ => Ok(V::bool(a.identical(b) == (op == "=="))),
            };
        }
        if a.is_user()
            || b.is_user()
            || a.fault().is_some()
            || b.fault().is_some()
            || a.class_name().is_some()
            || b.class_name().is_some()
        {
            let (l, r) = match op {
                "==" => ("__eq__", "__eq__"),
                "!=" => ("__ne__", "__ne__"),
                "<" => ("__lt__", "__gt__"),
                ">" => ("__gt__", "__lt__"),
                "<=" => ("__le__", "__ge__"),
                _ => ("__ge__", "__le__"),
            };
            if let Some(v) = self.dispatch_pair(a, b, l, r, true)? {
                return Ok(v);
            }
            if a.payload().is_some() || b.payload().is_some() {
                return self.compare(op, a.storage(), b.storage());
            }
        }
        if equality
            && let (
                Some(Obj::Record { kind: k, attrs: x }),
                Some(Obj::Record { kind: l, attrs: y }),
            ) = (a.obj(), b.obj())
            && k == l
            && matches!(k.as_str(), "ParamSpecArgs" | "ParamSpecKwargs")
        {
            return self.compare(
                op,
                &x.attr("__origin__").unwrap_or_default(),
                &y.attr("__origin__").unwrap_or_default(),
            );
        }
        if equality
            && let (Some(Obj::Record { kind: k, .. }), Some(Obj::Record { kind: l, .. })) =
                (a.obj(), b.obj())
            && k == l
            && matches!(k.as_str(), "UnionType" | "GenericAlias")
        {
            return Ok(V::bool(self.aliases_equal(a, b)? == (op == "==")));
        }
        if equality
            && (matches!(a.obj(), Some(Obj::Complex(..)))
                || matches!(b.obj(), Some(Obj::Complex(..))))
        {
            let eq = match (a.obj(), b.obj()) {
                (Some(Obj::Complex(x, y)), Some(Obj::Complex(p, q))) => x == p && y == q,
                (Some(Obj::Complex(re, im)), _) if b.is_num() => {
                    *im == 0.0 && number_order(&V::float(*re), b) == Some(Ordering::Equal)
                }
                (_, Some(Obj::Complex(re, im))) if a.is_num() => {
                    *im == 0.0 && number_order(a, &V::float(*re)) == Some(Ordering::Equal)
                }
                _ => false,
            };
            return Ok(V::bool(eq == (op == "==")));
        }
        if equality
            && a.identical(b)
            && !matches!(a.obj(),Some(Obj::Memory(m)) if m.active().is_ok())
        {
            return Ok(V::bool(op == "=="));
        }
        if equality
            && let (Some(Obj::Pattern(x, xa)), Some(Obj::Pattern(y, ya))) = (a.obj(), b.obj())
        {
            let same = x.flags == y.flags
                && x.binary == y.binary
                && x.words == y.words
                && self.equal(
                    &xa.attr("pattern").unwrap_or_default(),
                    &ya.attr("pattern").unwrap_or_default(),
                )?;
            return Ok(V::bool(same == (op == "==")));
        }
        if let (Some(Obj::Str(x)), Some(Obj::Str(y))) = (a.obj(), b.obj()) {
            let ord = if pytext::special(x) || pytext::special(y) {
                pytext::points(x).cmp(pytext::points(y))
            } else {
                x.cmp(y)
            };
            return Ok(V::bool(ordered(op, Some(ord))));
        }
        if let (Some(Obj::Bytes(x)), Some(Obj::Bytes(y))) = (a.obj(), b.obj()) {
            return Ok(V::bool(ordered(op, Some(x.cmp(y)))));
        }
        if matches!(a.obj(), Some(Obj::Memory(_))) || matches!(b.obj(), Some(Obj::Memory(_))) {
            if equality {
                return Ok(V::bool(buffer::Memory::equal(self, a, b)? == (op == "==")));
            }
            return Err(ty("memoryview does not support ordering"));
        }
        if a.is_buffer() && b.is_buffer() {
            let x = methods::binary::bytes_data(a)?;
            let y = methods::binary::bytes_data(b)?;
            return Ok(V::bool(ordered(op, Some(x.cmp(&y)))));
        }
        let pair = (a.id(), b.id());
        if self.comparisons.len() + self.stack.len() >= self.recursion_limit
            || self.stack_exhausted()
            || !self.comparisons.insert(pair)
        {
            return Err(err(
                "RecursionError",
                "maximum recursion depth exceeded in comparison",
            ));
        }
        let result = self.container_compare(op, a, b);
        self.comparisons.remove(&pair);
        result
    }
    fn container_compare(&mut self, op: &str, a: &V, b: &V) -> Py {
        let equality = matches!(op, "==" | "!=");
        let equal = match (a.obj(), b.obj()) {
            (Some(Obj::Cell(_)), Some(Obj::Cell(_))) => {
                let (x, y) = (a.cell_value(), b.cell_value());
                if let (Some(left), Some(right)) = (&x, &y) {
                    return self.compare(op, left, right);
                }
                return Ok(V::bool(ordered(op, Some(x.is_some().cmp(&y.is_some())))));
            }
            (Some(Obj::List(x)), Some(Obj::List(y))) => {
                if equality && x.borrow().len() != y.borrow().len() {
                    return Ok(V::bool(op == "!="));
                }
                let mut index = 0;
                loop {
                    // Never borrow an element across __eq__. It can mutate
                    // both lists, including deleting the mismatch itself.
                    let pair = x
                        .borrow()
                        .get(index)
                        .cloned()
                        .zip(y.borrow().get(index).cloned());
                    let Some((left, right)) = pair else { break };
                    if !self.same_or_equal(&left, &right)? {
                        let current = x
                            .borrow()
                            .get(index)
                            .cloned()
                            .zip(y.borrow().get(index).cloned());
                        let Some((a, b)) = current else { break };
                        return if equality {
                            Ok(V::bool(op == "!="))
                        } else {
                            self.compare(op, &a, &b)
                        };
                    }
                    index += 1;
                }
                return Ok(V::bool(ordered(
                    op,
                    Some(x.borrow().len().cmp(&y.borrow().len())),
                )));
            }
            (Some(Obj::Tuple(x)), Some(Obj::Tuple(y))) => return self.seq_compare(op, x, y),
            (Some(Obj::Dict(x, _)), Some(Obj::Dict(y, _))) if equality => {
                let mut eq = x.len() == y.len();
                if eq {
                    for (k, v) in x.snapshot() {
                        let Some(val) = self.lookup(b, &k)? else {
                            eq = false;
                            break;
                        };
                        if !self.same_or_equal(&v, &val)? {
                            eq = false;
                            break;
                        }
                    }
                }
                eq
            }
            _ if (a.set_view() || b.set_view())
                && (a.is_set() || a.set_view())
                && (b.is_set() || b.set_view()) =>
            {
                if matches!(op, ">" | ">=") {
                    return self.container_compare(if op == ">" { "<" } else { "<=" }, b, a);
                }
                let mut subset = ordered(
                    if equality { "==" } else { op },
                    Some(self.length(a)?.cmp(&self.length(b)?)),
                );
                if subset {
                    let iterator = self.iter(a)?;
                    while let Some(x) = self.next(&iterator)? {
                        if !self.contains(b, &x)? {
                            subset = false;
                            break;
                        }
                    }
                }
                if !equality {
                    return Ok(V::bool(subset));
                }
                subset
            }
            (Some(Obj::Set(x, _)), Some(Obj::Set(y, _))) => {
                if matches!(op, ">" | ">=") {
                    return self.container_compare(if op == ">" { "<" } else { "<=" }, b, a);
                }
                let mut subset = ordered(
                    if equality { "==" } else { op },
                    Some(x.len().cmp(&y.len())),
                );
                if subset {
                    for (k, _) in x.snapshot() {
                        if self.lookup(b, &k)?.is_none() {
                            subset = false;
                            break;
                        }
                    }
                }
                if !equality {
                    return Ok(V::bool(subset));
                }
                subset
            }
            (Some(Obj::Range(left)), Some(Obj::Range(right))) if equality => {
                let [x, y, s] = left.as_ref();
                let [u, v, t] = right.as_ref();
                let n = sequence::range_len(x, y, s);
                n == sequence::range_len(u, v, t)
                    && (n.is_zero() || (x == u && (n.is_one() || s == t)))
            }
            _ if equality && a.namespace().is_some() && b.namespace().is_some() => {
                self.equal(a.namespace().unwrap(), b.namespace().unwrap())?
            }
            (Some(Obj::Slice(x, y, s)), Some(Obj::Slice(u, v, t))) if equality => {
                self.equal(x, u)? && self.equal(y, v)? && self.equal(s, t)?
            }
            (Some(Obj::Bound(x, y)), Some(Obj::Bound(u, v))) if equality => {
                y.identical(v)
                    && (x.identical(u)
                        || matches!((x.obj(),u.obj()),(Some(Obj::Native(a)),Some(Obj::Native(b))) if a==b))
            }
            _ if equality => false,
            _ => {
                return Err(ty(format!(
                    "'{op}' not supported between instances of '{}' and '{}'",
                    a.comparison_name(),
                    b.comparison_name()
                )));
            }
        };
        Ok(V::bool(equal == (op == "==")))
    }
    fn seq_compare(&mut self, op: &str, x: &[V], y: &[V]) -> Py {
        for (a, b) in x.iter().zip(y) {
            if !self.same_or_equal(a, b)? {
                return match op {
                    "==" => Ok(V::FALSE),
                    "!=" => Ok(V::TRUE),
                    _ => self.compare(op, a, b),
                };
            }
        }
        Ok(V::bool(ordered(op, Some(x.len().cmp(&y.len())))))
    }
    pub fn contains(&mut self, obj: &V, item: &V) -> Py<bool> {
        if let Some(target) = obj.proxy_value()? {
            return self.contains(&target, item);
        }
        match obj.obj() {
            Some(Obj::FrameLocals(env)) => Ok(self.proxy_lookup(env, item)?.is_some()),
            Some(Obj::View(d, View::Keys, _) | Obj::Proxy(d)) => self.contains(d, item),
            Some(Obj::View(d, View::Items, _)) => {
                if let Some(Obj::Tuple(pair)) = item.storage().obj()
                    && pair.len() == 2
                    && let Some(v) = self.lookup(d, &pair[0])?
                {
                    return self.same_or_equal(&v, &pair[1]);
                }
                Ok(false)
            }
            Some(Obj::Dict(..) | Obj::Set(..)) => Ok(self.lookup(obj, item)?.is_some()),
            Some(Obj::Str(s)) => Ok(s.contains(item.as_str()?)),
            Some(Obj::Bytes(_) | Obj::ByteArray(_)) => self.with_buffer(obj, false, |vm, view| {
                if item.is_buffer() || vm.custom_buffer(item)? {
                    let t = vm.buffer_bytes(item)?;
                    return Ok(
                        t.is_empty() || view.bytes(false)?.windows(t.len()).any(|w| w == &t[..])
                    );
                }
                let b = vm.byte(item)?;
                Ok(view.bytes(false)?.contains(&b))
            }),
            Some(Obj::Range(range)) if item.is_int() => {
                let [start, stop, step] = range.as_ref();
                let i = item.integer().unwrap();
                let inside = if step.is_positive() {
                    start <= &i && &i < stop
                } else {
                    stop < &i && &i <= start
                };
                Ok(inside && ((&i - start) % step).is_zero())
            }
            _ => {
                if (obj.is_user() || obj.fault().is_some() || obj.class_name().is_some())
                    && let Some(m) = self.special(obj, "__contains__")?
                {
                    let val = self.call1(&m, item)?;
                    return self.truth(&val);
                }
                if let Some(data) = obj.payload() {
                    return self.contains(data, item);
                }
                let it = match self.iter(obj) {
                    Err(e)
                        if e.is_err("TypeError")
                            && self.special(obj, "__iter__")?.is_none()
                            && self.special(obj, "__getitem__")?.is_none() =>
                    {
                        return Err(ty(format!(
                            "argument of type '{}' is not a container or iterable",
                            obj.type_name()
                        )));
                    }
                    other => other?,
                };
                while let Some(v) = self.next(&it)? {
                    if self.same_or_equal(&v, item)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }
}
