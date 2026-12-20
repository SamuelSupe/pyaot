//! Exception-group projections preserve the original tree and leaf identity.
//! A bare re-raise merges back into this tree. A fresh raise has a different
//! traceback and is combined as a separate exception.
use super::*;

impl Vm {
    fn check_group_condition(&mut self, cond: &V, handler: bool) -> Py<bool> {
        let check = |cls: &V| -> Py<()> {
            if !self.subtype(cls, &self.classes["BaseException"]) {
                return Err(ty(
                    "catching classes that do not inherit from BaseException is not allowed",
                ));
            }
            if handler && self.subtype(cls, &self.classes["BaseExceptionGroup"]) {
                return Err(ty(
                    "catching ExceptionGroup with except* is not allowed. Use except instead.",
                ));
            }
            Ok(())
        };
        match cond.obj() {
            Some(Obj::Tuple(items)) => {
                for c in items {
                    check(c)?
                }
            }
            Some(Obj::Class(_)) => check(cond)?,
            _ if !handler => {
                if self
                    .builtin_call("callable", std::slice::from_ref(cond), &Kw::new())?
                    .identical(&V::TRUE)
                {
                    return Ok(true);
                }
                return Err(ty(
                    "expected an exception type, a tuple of exception types, or a callable",
                ));
            }
            _ => {
                return Err(ty(
                    "catching classes that do not inherit from BaseException is not allowed",
                ));
            }
        }
        Ok(false)
    }
    fn derive_group(&mut self, base: &V, items: Vec<V>) -> Py {
        if items.is_empty() {
            return ok();
        }
        let original = base.fault().ok_or_else(|| ty("expected exception group"))?;
        let result = self.call_method(base, "derive", &[V::list(items)])?;
        let derived = result
            .fault()
            .filter(|e| e.group.is_some())
            .ok_or_else(|| ty("derive must return an instance of BaseExceptionGroup"))?;
        derived.trace.replace(original.trace.borrow().clone());
        derived.traceback.replace(self.traceback(base));
        derived.reflected.set(derived.trace.borrow().len());
        derived.cause.replace(original.cause.borrow().clone());
        derived.context.replace(original.context.borrow().clone());
        derived.suppress.set(original.suppress.get());
        if let Some(notes) = original.fields().attr("__notes__")
            && let Ok(values) = self.collect_iter(&notes)
        {
            derived.fields().put("__notes__", V::list(values));
        }
        Ok(result)
    }
    fn partition_group(
        &mut self,
        ex: &V,
        test: &GroupTest<'_>,
        both: bool,
        depth: usize,
    ) -> Py<(V, V)> {
        if depth > self.recursion_limit || self.stack_exhausted() {
            return Err(err(
                "RecursionError",
                "maximum recursion depth exceeded while splitting exception group",
            ));
        }
        let Some(f) = ex.fault() else {
            return Err(ty("expected exception"));
        };
        let matched = match test {
            GroupTest::Classes(cls) => self.matches_error(ex, cls)?,
            GroupTest::Predicate(func) => {
                let result = self.call1(func, ex)?;
                self.truth(&result)?
            }
            GroupTest::Leaves(ids) => f.group.is_none() && ids.contains(&ex.id()),
        };
        if matched {
            return Ok((ex.clone(), V::NONE));
        }
        let Some((_, children)) = &f.group else {
            return Ok((V::NONE, ex.clone()));
        };
        let mut hit = vec![];
        let mut rest = vec![];
        for e in self.collect_iter(children)? {
            let (a, b) = self.partition_group(&e, test, both, depth + 1)?;
            if !a.is_none() {
                hit.push(a)
            }
            if both && !b.is_none() {
                rest.push(b)
            }
        }
        Ok((self.derive_group(ex, hit)?, self.derive_group(ex, rest)?))
    }
    pub fn group_method(&mut self, base: &V, n: &str, cond: &V) -> Py {
        let Some((message, _)) = base.fault().and_then(|f| f.group.as_ref()) else {
            return Err(ty("expected exception group"));
        };
        if n == "derive" {
            return self.new_exception(
                &self.classes["BaseExceptionGroup"].clone(),
                &[message.clone(), cond.clone()],
            );
        }
        let test = if self.check_group_condition(cond, false)? {
            GroupTest::Predicate(cond)
        } else {
            GroupTest::Classes(cond)
        };
        let (a, b) = self.partition_group(base, &test, n == "split", 0)?;
        Ok(if n == "subgroup" {
            a
        } else {
            V::tuple(vec![a, b])
        })
    }
    pub fn split_group(&mut self, fr: &mut Frame, ex: &V, cls: &V) -> Py {
        self.check_group_condition(cls, true)?;
        if ex.is_none() {
            return Ok(V::tuple(vec![V::NONE, V::NONE]));
        }
        if ex.fault().is_some_and(|f| f.group.is_some()) && !self.matches_error(ex, cls)? {
            let pair = self.call_method(ex, "split", std::slice::from_ref(cls))?;
            let Some(Obj::Tuple(parts)) = pair.storage().obj() else {
                return Err(ty(format!(
                    "split must return a tuple, not {}",
                    pair.type_name()
                )));
            };
            if parts.len() < 2 {
                return Err(ty(format!(
                    "split must return a 2-tuple, got tuple of size {}",
                    parts.len()
                )));
            }
            return Ok(V::tuple(parts[..2].to_vec()));
        }
        let (mut hit, rest) = self.partition_group(ex, &GroupTest::Classes(cls), true, 0)?;
        if !hit.is_none() && hit.fault().is_some_and(|f| f.group.is_none()) {
            hit = self.new_exception(
                &self.classes["BaseExceptionGroup"].clone(),
                &[V::str(""), V::tuple(vec![hit])],
            )?;
            self.add_traceback_frame(fr, hit.fault().unwrap(), true);
        }
        Ok(V::tuple(vec![hit, rest]))
    }
    pub fn merge_group(&mut self, raised: &V, rest: &V) -> Py {
        let mut errors = self.collect_iter(raised)?;
        if !rest.is_none() {
            errors.push(rest.clone());
        }
        if errors.is_empty() {
            return ok();
        }
        if let Some(original) = self.handled.last().cloned()
            && let Some(f) = original.fault()
            && f.group.is_some()
        {
            let mut reraised = HashSet::new();
            let mut fresh = vec![];
            let tb = self.traceback(&original);
            for e in errors {
                let Some(candidate) = e.fault() else {
                    return Err(ty("expected exception"));
                };
                if tb.identical(&self.traceback(&e))
                    && f.cause.borrow().identical(&candidate.cause.borrow())
                    && f.context.borrow().identical(&candidate.context.borrow())
                {
                    let mut pending = vec![e];
                    while let Some(item) = pending.pop() {
                        if let Some((_, children)) = item.fault().and_then(|v| v.group.as_ref()) {
                            pending.extend(self.collect_iter(children)?);
                        } else {
                            reraised.insert(item.id());
                        }
                    }
                } else {
                    fresh.push(e)
                }
            }
            if !reraised.is_empty() {
                let (remaining, _) =
                    self.partition_group(&original, &GroupTest::Leaves(&reraised), false, 0)?;
                if !remaining.is_none() {
                    fresh.push(remaining)
                }
            }
            errors = fresh;
        }
        match errors.len() {
            0 => ok(),
            1 => Err(errors.pop().unwrap()),
            _ => Err(self.new_exception(
                &self.classes["BaseExceptionGroup"].clone(),
                &[V::str(""), V::list(errors)],
            )?),
        }
    }
}

enum GroupTest<'a> {
    Classes(&'a V),
    Predicate(&'a V),
    Leaves(&'a HashSet<u64>),
}
