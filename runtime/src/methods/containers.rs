use super::*;
impl Vm {
    pub(crate) fn sequence_method(&mut self, o: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        if n != "sort" {
            no_kw(n, kw)?;
        }
        if matches!(n, "count" | "index") {
            arity(
                n,
                args,
                1,
                if n == "count" || matches!(o.obj(), Some(Obj::Range(..))) {
                    1
                } else {
                    3
                },
            )?;
            if let Some(Obj::Range(range)) = o.obj()
                && args[0].is_int()
            {
                let [start, _, step] = range.as_ref();
                let exists = self.contains(o, &args[0])?;
                if n == "count" {
                    return Ok(V::int(i64::from(exists)));
                }
                if !exists {
                    return Err(value_error("value is not in range"));
                }
                return Ok(V::big((args[0].integer().unwrap() - start) / step));
            }
            let begin = args.get(1).cloned().unwrap_or_default();
            let end = args.get(2).cloned().unwrap_or_default();
            let (begin, end, _) = self.slice_parts(&begin, &end, &V::NONE)?;
            let (i, j, _) = sequence::indices(&begin, &end, &V::NONE, self.length(o)?)?;
            let mut count = 0;
            for pos in i..j {
                let v = match self.get_item(o, &V::int(pos)) {
                    Ok(v) => v,
                    Err(e) if e.is_err("IndexError") => break,
                    Err(e) => return Err(e),
                };
                if self.same_or_equal(&v, &args[0])? {
                    if n == "index" {
                        return Ok(V::int(pos));
                    }
                    count += 1;
                }
            }
            if n == "index" {
                return Err(value_error(format!(
                    "{} is not in {}",
                    self.repr(&args[0])?,
                    o.type_name()
                )));
            }
            return Ok(V::int(count));
        }
        let list = o.as_list()?;
        match n {
            "append" => {
                arity(n, args, 1, 1)?;
                list.borrow_mut().push(args[0].clone());
            }
            "extend" => {
                arity(n, args, 1, 1)?;
                return self.extend(o, &args[0]);
            }
            "clear" => {
                arity(n, args, 0, 0)?;
                list.borrow_mut().clear();
            }
            "insert" => {
                arity(n, args, 2, 2)?;
                let i = self.index(&args[0])?;
                let len = list.borrow().len() as i64;
                let i = if i < 0 { (len + i).max(0) } else { i.min(len) };
                list.borrow_mut().insert(i as usize, args[1].clone());
            }
            "copy" => {
                arity(n, args, 0, 0)?;
                return Ok(V::list(list.borrow().clone()));
            }
            "pop" => {
                arity(n, args, 0, 1)?;
                let i = if let Some(v) = args.first() {
                    self.index(v)?
                } else {
                    -1
                };
                let len = list.borrow().len() as i64;
                if len == 0 {
                    return Err(index_error("pop from empty list"));
                }
                let i = if i < 0 { len + i } else { i };
                if i < 0 || i >= len {
                    return Err(index_error("pop index out of range"));
                }
                return Ok(list.borrow_mut().remove(i as usize));
            }
            "remove" => {
                arity(n, args, 1, 1)?;
                let mut pos = 0;
                loop {
                    let item = list.borrow().get(pos).cloned();
                    let Some(item) = item else {
                        return Err(value_error("list.remove(x): x not in list"));
                    };
                    if self.same_or_equal(&item, &args[0])? {
                        if pos < list.borrow().len() {
                            list.borrow_mut().remove(pos);
                        }
                        break;
                    }
                    pos += 1;
                }
            }
            "reverse" => {
                arity(n, args, 0, 0)?;
                list.borrow_mut().reverse();
            }
            "sort" => {
                arity(n, args, 0, 0)?;
                let mut values = list.take();
                let result = self.sort(&mut values, kw);
                // Destructors of temporary keys run while the input is detached.
                // A fresh Vec has no capacity, even an append followed by pop
                // leaves a trace until the original elements are restored.
                gc::check(self);
                let changed = list.replace(values).capacity() != 0;
                result?;
                if changed {
                    return Err(value_error("list modified during sort"));
                }
            }
            _ => return Err(attr_error(o, n)),
        }
        ok()
    }
    pub(crate) fn dict_method(&mut self, o: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        if n != "update" {
            no_kw(n, kw)?;
        }
        if o.frozen() && matches!(n, "pop" | "popitem" | "clear" | "update" | "setdefault") {
            return Err(attr_error(o, n));
        }
        let m = o.map()?;
        match n {
            "keys" | "values" | "items" => {
                arity(n, args, 0, 0)?;
                Ok(V::new(Obj::View(
                    o.clone(),
                    match n {
                        "items" => View::Items,
                        "values" => View::Values,
                        _ => View::Keys,
                    },
                    false,
                )))
            }
            "get" | "pop" | "setdefault" => {
                arity(n, args, 1, 2)?;
                let k = &args[0];
                if n == "setdefault" {
                    return self.map_default(o, k, args.get(1).unwrap_or(&V::NONE));
                }
                let val = if n == "pop" {
                    self.remove_item(o, k)?
                } else {
                    self.lookup(o, k)?
                };
                if let Some(v) = val {
                    return Ok(v);
                }
                if n == "pop" && args.len() < 2 {
                    return Err(self.key_error(k));
                }
                let default = args.get(1).cloned().unwrap_or_default();
                Ok(default)
            }
            "clear" => {
                arity(n, args, 0, 0)?;
                m.clear();
                ok()
            }
            "popitem" => {
                arity(n, args, 0, 0)?;
                let (k, v) = m
                    .pop_last()
                    .ok_or_else(|| err("KeyError", "popitem(): dictionary is empty"))?;
                Ok(V::tuple(vec![k, v]))
            }
            "copy" => {
                arity(n, args, 0, 0)?;
                if o.frozen() {
                    return Ok(o.clone());
                }
                let d = V::dict();
                self.update(&d, o, false)?;
                Ok(d)
            }
            "update" => {
                arity(n, args, 0, 1)?;
                if let Some(x) = args.first() {
                    self.update(o, x, false)?;
                }
                for (k, v) in kw {
                    o.put(k, v.clone())
                }
                ok()
            }
            "fromkeys" => self.standard("dict.fromkeys", args, kw),
            _ => Err(attr_error(o, n)),
        }
    }
    pub(super) fn set_method(&mut self, o: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        let m = o.map()?;
        match n {
            "add" => {
                arity(n, args, 1, 1)?;
                self.put_item(o, &args[0], &V::NONE)
            }
            "clear" => {
                arity(n, args, 0, 0)?;
                m.clear();
                ok()
            }
            "discard" | "remove" => {
                arity(n, args, 1, 1)?;
                if self.remove_item(o, &args[0])?.is_none() && n == "remove" {
                    return Err(self.key_error(&args[0]));
                }
                ok()
            }
            "pop" => {
                arity(n, args, 0, 0)?;
                let (k, _) = m
                    .pop_last()
                    .ok_or_else(|| err("KeyError", "pop from an empty set"))?;
                Ok(k)
            }
            "issubset" | "issuperset" => {
                arity(n, args, 1, 1)?;
                let rhs = self.construct("set", args, kw)?;
                self.compare(if n == "issubset" { "<=" } else { ">=" }, o, &rhs)
            }
            "copy"
            | "union"
            | "intersection"
            | "difference"
            | "symmetric_difference"
            | "update"
            | "intersection_update"
            | "difference_update"
            | "symmetric_difference_update" => {
                if n.starts_with("symmetric") {
                    arity(n, args, 1, 1)?
                }
                if n == "copy" {
                    arity(n, args, 0, 0)?;
                    if o.frozen() {
                        return Ok(o.clone());
                    }
                }
                let mut result = V::set(o.frozen());
                self.update(&result, o, false)?;
                let op = if n.starts_with("intersection") {
                    "&"
                } else if n.starts_with("difference") {
                    "-"
                } else if n.starts_with("symmetric") {
                    "^"
                } else {
                    "|"
                };
                for arg in args {
                    let rhs = if arg.is_set() {
                        arg.clone()
                    } else {
                        self.construct("set", std::slice::from_ref(arg), kw)?
                    };
                    result = self.set_op(op, &result, &rhs)?;
                }
                if n.ends_with("update") {
                    m.replace_from(result.map()?);
                    ok()
                } else {
                    Ok(result)
                }
            }
            _ => Err(attr_error(o, n)),
        }
    }
}
