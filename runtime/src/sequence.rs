use super::*;

pub fn range_len(start: &BigInt, stop: &BigInt, step: &BigInt) -> BigInt {
    if (step.is_positive() && start >= stop) || (step.is_negative() && start <= stop) {
        return BigInt::zero();
    }
    ((stop - start).abs() - 1) / step.abs() + 1
}
pub(crate) fn norm(i: i64, len: usize) -> Option<usize> {
    let i = if i < 0 { len as i64 + i } else { i };
    if i < 0 || i as usize >= len {
        None
    } else {
        Some(i as usize)
    }
}
fn slice_bound(v: &V) -> Py<i64> {
    let i = v
        .integer()
        .ok_or_else(|| ty("slice indices must be integers or None or have an __index__ method"))?;
    Ok(i.to_i64()
        .unwrap_or_else(|| if i.is_negative() { i64::MIN } else { i64::MAX }))
}
pub fn indices(a: &V, b: &V, c: &V, len: usize) -> Py<(i64, i64, i64)> {
    let step = if c.is_none() { 1 } else { slice_bound(c)? };
    if step == 0 {
        return Err(value_error("slice step cannot be zero"));
    }
    let n = len as i64;
    let (lo, hi) = if step < 0 { (-1, n - 1) } else { (0, n) };
    let bound = |x: &V, default: i64| -> Py<i64> {
        if x.is_none() {
            return Ok(default);
        }
        let i = slice_bound(x)?;
        Ok((if i < 0 { n + i } else { i }).clamp(lo, hi))
    };
    Ok((
        bound(a, if step < 0 { hi } else { lo })?,
        bound(b, if step < 0 { lo } else { hi })?,
        step,
    ))
}
pub(crate) fn positions(a: i64, b: i64, s: i64) -> impl Iterator<Item = usize> {
    std::iter::successors(Some(a), move |i| i.checked_add(s))
        .take_while(move |i| if s > 0 { *i < b } else { *i > b })
        .map(|i| i as usize)
}
fn assign<T>(dest: &mut Vec<T>, (i, j, s): (i64, i64, i64), rhs: Vec<T>, pinned: bool) -> Py<()> {
    if s == 1 {
        if pinned && rhs.len() != j.saturating_sub(i).max(0) as usize {
            return Err(buffer::pinned());
        }
        dest.splice(i as usize..j.max(i) as usize, rhs);
    } else {
        let idx: Vec<_> = positions(i, j, s).collect();
        if idx.len() != rhs.len() {
            return Err(value_error(format!(
                "attempt to assign sequence of size {} to extended slice of size {}",
                rhs.len(),
                idx.len()
            )));
        }
        for (index, value) in idx.into_iter().zip(rhs) {
            dest[index] = value;
        }
    }
    Ok(())
}
fn remove<T>(dest: &mut Vec<T>, (i, j, s): (i64, i64, i64), pinned: bool) -> Py<()> {
    if (s > 0 && i >= j) || (s < 0 && i <= j) {
        return Ok(());
    }
    if pinned {
        return Err(buffer::pinned());
    }
    if s == 1 {
        dest.drain(i as usize..j as usize);
    } else {
        let mut pos = 0i64;
        dest.retain(|_| {
            let n = pos;
            pos += 1;
            let inside = if s > 0 {
                n >= i && n < j
            } else {
                n <= i && n > j
            };
            !inside || (n - i) % s != 0
        });
    }
    Ok(())
}

impl Vm {
    pub fn length(&mut self, x: &V) -> Py<usize> {
        if let Some(target) = x.proxy_value()? {
            return self.length(&target);
        }
        Ok(match x.obj() {
            Some(Obj::Memory(m)) => m.len()?,
            Some(Obj::Str(s)) => s.chars_len(),
            Some(Obj::Bytes(b)) => b.len(),
            Some(Obj::ByteArray(b)) => b.borrow().len(),
            Some(Obj::Tuple(v)) => v.len(),
            Some(Obj::List(v)) => v.borrow().len(),
            Some(Obj::Dict(m, _) | Obj::Set(m, _)) => m.len(),
            Some(Obj::View(d, _, _)) => d.map()?.len(),
            Some(Obj::Proxy(d)) => return self.length(d),
            Some(Obj::FrameLocals(env)) => self.locals_snapshot(env.as_env())?.map()?.len(),
            Some(Obj::Range(range)) => {
                let [a, b, s] = range.as_ref();
                range_len(a, b, s)
                    .to_i64()
                    .ok_or_else(|| overflow("Python int too large to convert to C ssize_t"))?
                    as usize
            }
            Some(Obj::Instance { .. } | Obj::Class(_) | Obj::Exception(_))
                if let Some(f) = self.special(x, "__len__")? =>
            {
                let value = self.call0(&f)?;
                let n = self.index_integer(&value)?;
                if n.is_negative() {
                    return Err(value_error("__len__() should return >= 0"));
                }
                n.to_isize()
                    .ok_or_else(|| overflow("Python int too large to convert to C ssize_t"))?
                    as usize
            }
            _ if let Some(data) = x.payload() => return self.length(data),
            _ => {
                return Err(ty(format!(
                    "object of type '{}' has no len()",
                    x.type_name()
                )));
            }
        })
    }
    fn item_index(&mut self, key: &V, kind: &str) -> Py<i64> {
        if !key.storage().is_int()
            && self
                .class_lookup(&self.type_of(key)?, "__index__")
                .is_none()
            && key.proxy_value()?.is_none()
        {
            return Err(ty(format!(
                "{kind} indices must be integers or slices, not {}",
                key.type_name()
            )));
        }
        self.index(key).map_err(|e| {
            if e.is_err("OverflowError") {
                index_error("cannot fit index into an index-sized integer")
            } else {
                e
            }
        })
    }
    pub fn index(&mut self, index: &V) -> Py<i64> {
        if let Some(i) = index.small() {
            return Ok(i);
        }
        self.index_integer(index)?
            .to_i64()
            .ok_or_else(|| overflow("Python int too large to convert to C ssize_t"))
    }
    // Convert step, start and stop before borrowing the container. A user
    // __index__ may run arbitrary code, including resizing that container.
    pub fn slice_parts(&mut self, start: &V, stop: &V, step: &V) -> Py<(V, V, V)> {
        let as_idx = |cx: &mut Vm, v: &V| {
            if v.is_none() || v.is_int() {
                Ok(v.clone())
            } else {
                cx.index_integer(v).map(V::big)
            }
        };
        let z = as_idx(self, step)?;
        if z.small() == Some(0) {
            return Err(value_error("slice step cannot be zero"));
        }
        Ok((as_idx(self, start)?, as_idx(self, stop)?, z))
    }
    pub fn wide_indices(
        &mut self,
        start: &V,
        stop: &V,
        step: &V,
        len: BigInt,
    ) -> Py<(BigInt, BigInt, BigInt)> {
        if len.is_negative() {
            return Err(value_error("length should not be negative"));
        }
        let (x, y, z) = self.slice_parts(start, stop, step)?;
        let stride = z.integer().unwrap_or_else(BigInt::one);
        let lo = if stride.is_negative() {
            BigInt::from(-1)
        } else {
            BigInt::zero()
        };
        let hi = &len + &lo;
        let bound = |x: &V, default: &BigInt| {
            let Some(mut i) = x.integer() else {
                return default.clone();
            };
            if i.is_negative() {
                i += &len
            }
            i.clamp(lo.clone(), hi.clone())
        };
        let (a, b) = if stride.is_negative() {
            (&hi, &lo)
        } else {
            (&lo, &hi)
        };
        Ok((bound(&x, a), bound(&y, b), stride))
    }
    pub fn get_item(&mut self, a: &V, k: &V) -> Py {
        if let Some(target) = a.proxy_value()? {
            return self.get_item(&target, k);
        }
        if let Some(Obj::Memory(m)) = a.obj() {
            return m.get(self, a, k);
        }
        if let Some(Obj::FrameLocals(env)) = a.obj() {
            return self.proxy_lookup(env, k)?.ok_or_else(|| self.key_error(k));
        }
        if let Some(Obj::Proxy(d)) = a.obj() {
            return self.get_item(d, k);
        }
        if a.is_dict() {
            return self.lookup(a, k)?.ok_or_else(|| self.key_error(k));
        }
        if matches!(a.obj(),Some(Obj::Record{kind,..}) if kind=="Match") {
            return self.match_method(a, "group", std::slice::from_ref(k), &Kw::new());
        }
        if a.is_user() || a.fault().is_some() {
            if let Some(m) = self.special(a, "__getitem__")? {
                return self.call1(&m, k);
            }
            if a.payload().is_some() {
                return self.inherited_item(a, k);
            }
            return Err(ty(format!(
                "'{}' object is not subscriptable",
                a.type_name()
            )));
        }
        if matches!(a.obj(),Some(Obj::Record{kind,..}) if matches!(kind.as_str(),"GenericAlias"|"UnionType"))
        {
            return self.specialize_alias(a, k);
        }
        if let Some(Obj::Record { kind, attrs }) = a.obj()
            && kind == "TypeAliasType"
            && matches!(attrs.attr("__type_params__").as_ref().and_then(V::obj),Some(Obj::Tuple(ts)) if ts.is_empty())
        {
            return Err(ty("Only generic type aliases are subscriptable"));
        }
        if matches!(a.obj(),Some(Obj::Record{kind,..}) if matches!(kind.as_str(),"_SpecialForm"|"TypeAliasType"))
        {
            return self.generic_alias(a, k);
        }
        if let Some(Obj::Class(c)) = a.obj() {
            if let Some(f) = self.special(a, "__getitem__")? {
                return self.call1(&f, k);
            }
            if self.class_lookup(a, "__class_getitem__").is_some() {
                let f = self.get_attr(a, "__class_getitem__")?;
                if f.is_none() {
                    return Err(ty(format!("type '{}' is not subscriptable", c.name)));
                }
                return self.call1(&f, k);
            }
            if a.identical(&self.classes["UnionType"])
                || self.subtype(a, &self.classes["BaseExceptionGroup"])
                || a.base_kind().as_deref() == Some("partial")
                || matches!(
                    c.name.as_str(),
                    "list"
                        | "tuple"
                        | "set"
                        | "frozenset"
                        | "dict"
                        | "frozendict"
                        | "type"
                        | "enumerate"
                        | "reversed"
                        | "map"
                        | "filter"
                        | "zip"
                        | "partial"
                        | "SimpleQueue"
                )
                || self.class_lookup(a, "_is_abc").is_some()
                || self.class_lookup(a, "_is_generic").is_some()
                || c.attrs
                    .attr("__type_params__")
                    .is_some_and(|v| matches!(v.obj(),Some(Obj::Tuple(xs)) if !xs.is_empty()))
            {
                return self.generic_alias(a, k);
            }
            return Err(ty(format!("type '{}' is not subscriptable", c.name)));
        }
        if let Some(Obj::Slice(x, y, z)) = k.obj() {
            if let Some(Obj::Range(range)) = a.obj() {
                let [start, stop, step] = range.as_ref();
                let (i, j, s) = self.wide_indices(x, y, z, range_len(start, stop, step))?;
                return Ok(V::range(start + step * i, start + step * j, step * s));
            }
            let (x, y, z) = self.slice_parts(x, y, z)?;
            let len = self.length(a)?;
            let (i, j, s) = indices(&x, &y, &z, len)?;
            let it = positions(i, j, s);
            return Ok(match a.obj() {
                Some(Obj::Tuple(_) | Obj::Bytes(_) | Obj::Str(_))
                    if i == 0 && j == len as i64 && s == 1 =>
                {
                    a.clone()
                }
                Some(Obj::List(l)) => V::list(it.map(|n| l.borrow()[n].clone()).collect()),
                Some(Obj::Tuple(t)) => V::tuple(it.map(|n| t[n].clone()).collect()),
                Some(Obj::Str(t)) if s == 1 => V::str(t.range(i as usize, j.max(i) as usize)),
                Some(Obj::Str(t)) => {
                    let chars = pytext::units(t).collect::<Vec<_>>();
                    V::str(it.map(|n| chars[n]).collect::<String>())
                }
                Some(Obj::Bytes(t)) => V::bytes(it.map(|n| t[n]).collect()),
                Some(Obj::ByteArray(t)) => V::bytearray(it.map(|n| t.borrow()[n]).collect()),
                _ => {
                    return Err(ty(format!(
                        "'{}' object is not subscriptable",
                        a.type_name()
                    )));
                }
            });
        }
        if !k.storage().is_int()
            && self.class_lookup(&self.type_of(k)?, "__index__").is_none()
            && k.proxy_value()?.is_none()
        {
            let kind = a.type_name();
            let name = match a.obj() {
                Some(Obj::Bytes(_)) => "byte",
                Some(Obj::Str(_)) => {
                    return Err(ty(format!(
                        "string indices must be integers, not '{}'",
                        k.type_name()
                    )));
                }
                Some(Obj::List(_) | Obj::Tuple(_) | Obj::ByteArray(_) | Obj::Range(..)) => {
                    kind.as_ref()
                }
                _ => {
                    return Err(ty(format!(
                        "'{}' object is not subscriptable",
                        a.type_name()
                    )));
                }
            };
            return Err(ty(format!(
                "{name} indices must be integers or slices, not {}",
                k.type_name()
            )));
        }
        if let Some(Obj::Range(range)) = a.obj() {
            let [start, stop, step] = range.as_ref();
            let mut i = self.index_integer(k)?;
            let n = range_len(start, stop, step);
            if i.is_negative() {
                i += &n;
            }
            if i.is_negative() || i >= n {
                return Err(index_error("range object index out of range"));
            }
            return Ok(V::big(start + step * i));
        }
        let i = self.index(k).map_err(|e| {
            if e.is_err("OverflowError") {
                index_error("cannot fit index into an index-sized integer")
            } else {
                e
            }
        })?;
        let pos = |n: usize| {
            norm(i, n).ok_or_else(|| index_error(format!("{} index out of range", a.type_name())))
        };
        Ok(match a.obj() {
            Some(Obj::List(l)) => {
                let l = l.borrow();
                l[pos(l.len())?].clone()
            }
            Some(Obj::Tuple(t)) => t[pos(t.len())?].clone(),
            Some(Obj::Bytes(t)) => V::int(t[pos(t.len())?] as i64),
            Some(Obj::ByteArray(t)) => {
                let t = t.borrow();
                V::int(t[pos(t.len())?] as i64)
            }
            Some(Obj::Str(t)) => {
                let index = pos(t.chars_len())?;
                V::str(t.range(index, index + 1))
            }
            _ => {
                return Err(ty(format!(
                    "'{}' object is not subscriptable",
                    a.type_name()
                )));
            }
        })
    }
    pub fn set_item(&mut self, a: &V, k: &V, v: &V) -> Py {
        if let Some(Obj::FrameLocals(env)) = a.obj() {
            return self.proxy_assign(env, k, v);
        }
        if let Some(target) = a.proxy_value()? {
            return self.set_item(&target, k, v);
        }
        match a.obj() {
            Some(Obj::Memory(m)) => return m.set(self, a, k, v),
            Some(Obj::Dict(_, false)) => return self.put_item(a, k, v),
            Some(Obj::List(l)) => {
                if let Some(Obj::Slice(x, y, z)) = k.obj() {
                    let (x, y, z) = self.slice_parts(x, y, z)?;
                    let rhs = self.collect_iter(v)?;
                    let slice = indices(&x, &y, &z, l.borrow().len())?;
                    assign(&mut l.borrow_mut(), slice, rhs, false)?;
                } else {
                    let i = self.item_index(k, a.type_name().as_ref())?;
                    let pos = norm(i, l.borrow().len())
                        .ok_or_else(|| index_error("list assignment index out of range"))?;
                    l.borrow_mut()[pos] = v.clone();
                }
            }
            Some(Obj::ByteArray(b)) => {
                if let Some(Obj::Slice(x, y, z)) = k.obj() {
                    let (x, y, z) = self.slice_parts(x, y, z)?;
                    let rhs = self.collect_bytes(v)?;
                    let slice = indices(&x, &y, &z, b.borrow().len())?;
                    if rhs.is_empty() {
                        remove(&mut b.borrow_mut(), slice, b.exports.get() > 0)?;
                    } else {
                        assign(&mut b.borrow_mut(), slice, rhs, b.exports.get() > 0)?;
                    }
                } else {
                    let i = self.item_index(k, "bytearray")?;
                    let byte = self.byte(v)?;
                    let pos = norm(i, b.borrow().len())
                        .ok_or_else(|| index_error("bytearray index out of range"))?;
                    b.borrow_mut()[pos] = byte;
                }
            }
            _ if (a.is_user() || a.fault().is_some())
                && let Some(f) = self.special(a, "__setitem__")? =>
            {
                self.call(&f, &[k.clone(), v.clone()], &Kw::new())?;
            }
            _ if let Some(data) = a.payload() => return self.set_item(data, k, v),
            _ => {
                return Err(ty(format!(
                    "'{}' object does not support item assignment",
                    a.type_name()
                )));
            }
        }
        ok()
    }
    pub fn del_item(&mut self, a: &V, k: &V) -> Py {
        if let Some(Obj::FrameLocals(env)) = a.obj() {
            self.proxy_remove(env, k)?;
            return ok();
        }
        if let Some(target) = a.proxy_value()? {
            return self.del_item(&target, k);
        }
        match a.obj() {
            Some(Obj::Dict(_, false)) => {
                self.remove_item(a, k)?.ok_or_else(|| self.key_error(k))?;
            }
            Some(Obj::List(l)) => {
                if let Some(Obj::Slice(x, y, z)) = k.obj() {
                    let (x, y, z) = self.slice_parts(x, y, z)?;
                    let slice = indices(&x, &y, &z, l.borrow().len())?;
                    remove(&mut l.borrow_mut(), slice, false)?;
                } else {
                    let i = self.item_index(k, a.type_name().as_ref())?;
                    let pos = norm(i, l.borrow().len())
                        .ok_or_else(|| index_error("list assignment index out of range"))?;
                    l.borrow_mut().remove(pos);
                }
            }
            Some(Obj::ByteArray(b)) => {
                if let Some(Obj::Slice(x, y, z)) = k.obj() {
                    let (x, y, z) = self.slice_parts(x, y, z)?;
                    let slice = indices(&x, &y, &z, b.borrow().len())?;
                    remove(&mut b.borrow_mut(), slice, b.exports.get() > 0)?;
                } else {
                    let i = self.item_index(k, a.type_name().as_ref())?;
                    let pos = norm(i, b.borrow().len())
                        .ok_or_else(|| index_error("bytearray index out of range"))?;
                    b.check_resize(true)?;
                    b.borrow_mut().remove(pos);
                }
            }
            _ if (a.is_user() || a.fault().is_some())
                && let Some(f) = self.special(a, "__delitem__")? =>
            {
                self.call1(&f, k)?;
            }
            _ if let Some(data) = a.payload() => return self.del_item(data, k),
            _ => {
                return Err(ty(format!(
                    "'{}' object does not support item deletion",
                    a.type_name()
                )));
            }
        }
        ok()
    }
    pub fn extend(&mut self, a: &V, b: &V) -> Py {
        let l = a.as_list()?;
        if let Some(Obj::List(v)) = b.obj() {
            let xs = v.borrow().clone();
            l.borrow_mut().extend(xs);
        } else {
            let it = self.iter(b)?;
            if b.is_user() {
                let n = self.size_hint(b)?;
                l.borrow_mut().reserve(n.min(65536));
            }
            while let Some(x) = self.next(&it)? {
                l.borrow_mut().push(x);
            }
        }
        ok()
    }
    pub fn unpack(&mut self, v: &V, layout: u32) -> Py {
        let before = (layout & 0xffff) as usize;
        let tail = (layout >> 16) as usize;
        let it = self.iter(v).map_err(|error| {
            if error.is_err("TypeError")
                && self.type_of(v).is_ok_and(|cls| {
                    self.class_lookup(&cls, "__iter__").is_none()
                        && self.class_lookup(&cls, "__getitem__").is_none()
                })
            {
                ty(format!(
                    "cannot unpack non-iterable {} object",
                    v.type_name()
                ))
            } else {
                error
            }
        })?;
        let mut items = Vec::with_capacity(before + tail);
        for i in 0..before {
            let Some(x) = self.next(&it)? else {
                let exp = if tail > 0 {
                    format!("at least {}", before + tail - 1)
                } else {
                    before.to_string()
                };
                return Err(value_error(format!(
                    "not enough values to unpack (expected {exp}, got {i})"
                )));
            };
            items.push(x);
        }
        if tail > 0 {
            let mut rest = self.collect_iter(&it)?;
            if rest.len() < tail - 1 {
                return Err(value_error(format!(
                    "not enough values to unpack (expected at least {}, got {})",
                    before + tail - 1,
                    before + rest.len()
                )));
            }
            let suffix = rest.split_off(rest.len() + 1 - tail);
            items.push(V::list(rest));
            items.extend(suffix);
        } else if self.next(&it)?.is_some() {
            // Never invoke __len__ on an arbitrary iterable here; only exact
            // builtins have a reliable, side-effect-free length.
            let total = match v.obj() {
                Some(Obj::Tuple(values)) => Some(values.len()),
                Some(Obj::List(values)) => Some(values.borrow().len()),
                Some(Obj::Dict(values, false)) => Some(values.len()),
                _ => None,
            };
            let suffix = total
                .filter(|n| *n > before)
                .map(|n| format!(", got {n}"))
                .unwrap_or_default();
            return Err(value_error(format!(
                "too many values to unpack (expected {before}{suffix})"
            )));
        }
        Ok(V::tuple(items))
    }
    pub fn repeat(&mut self, v: &V, count: i64) -> Py {
        let n = count.max(0) as usize;
        let check = |size: usize| -> Py<usize> {
            size.checked_mul(n)
                .filter(|n| *n <= isize::MAX as usize)
                .ok_or_else(|| overflow("repeated sequence is too long"))
        };
        let repeated = |a: &[V]| -> Py<Vec<V>> {
            let len = check(a.len())?;
            let mut dest = vec![];
            dest.py_reserve_exact(len)?;
            dest.extend(a.iter().cycle().take(len).cloned());
            Ok(dest)
        };
        Ok(match v.obj() {
            Some(Obj::List(l)) => V::list(repeated(&l.borrow())?),
            Some(Obj::Tuple(_) | Obj::Bytes(_) | Obj::Str(_)) if n == 1 => v.clone(),
            Some(Obj::Tuple(t)) if t.is_empty() => v.clone(),
            Some(Obj::Tuple(t)) => V::tuple(repeated(t)?),
            Some(Obj::Str(s)) => {
                // Overflow is defined in code points, while storage is UTF-8.
                // A valid character count can still exceed the allocator limit.
                check(pytext::len(s))?;
                let size = s
                    .len()
                    .checked_mul(n)
                    .filter(|n| *n <= isize::MAX as usize)
                    .ok_or_else(|| err("MemoryError", ""))?;
                let mut output = String::new();
                output.py_reserve_exact(size)?;
                if size > 0 {
                    output.push_str(s);
                    while output.len() < size {
                        output.extend_from_within(..output.len().min(size - output.len()));
                    }
                }
                V::str(output)
            }
            Some(Obj::Bytes(_) | Obj::ByteArray(_)) => {
                let data = methods::binary::bytes_data(v)?;
                let len = check(data.len())?;
                let mut result = vec![];
                result.py_reserve_exact(len)?;
                result.extend(data.iter().cycle().take(len).copied());
                V::binary_data(matches!(v.obj(), Some(Obj::ByteArray(_))), result)
            }
            _ => {
                return Err(ty(format!(
                    "can't multiply sequence by non-int of type '{}'",
                    v.type_name()
                )));
            }
        })
    }
}
