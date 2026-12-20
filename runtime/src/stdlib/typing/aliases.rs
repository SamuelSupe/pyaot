//! Native generic aliases and PEP 604 unions. Parameter discovery is
//! lazy: hooks are allowed to inspect the alias and change other objects.
use super::*;

fn arguments(key: &V) -> Vec<V> {
    match key.storage().obj() {
        Some(Obj::Tuple(items)) => items.to_vec(),
        _ => vec![key.clone()],
    }
}
fn attr(x: &V, k: &str) -> Option<V> {
    x.attrs()?.attr(k)
}
fn is_param(x: &V, kind: &str) -> bool {
    matches!(x.obj(),Some(Obj::Record{kind:k,..}) if k==kind)
}
fn field(x: &V, key: &str) -> Py {
    attr(x, key).ok_or_else(|| ty(format!("missing {key} on type expression")))
}
fn push_distinct(result: &mut Vec<V>, value: &V) {
    if !result.iter().any(|item| item.identical(value)) {
        result.push(value.clone())
    }
}

impl Vm {
    fn parameters_of(&mut self, item: &V, result: &mut Vec<V>, seen: &mut HashSet<u64>) -> Py<()> {
        if item.class_name().is_some() {
            return Ok(());
        }
        if self.get_optional(item, "__typing_subst__")?.is_some() {
            push_distinct(result, item);
        } else if let Some(nested) = self.get_optional(item, "__parameters__")? {
            if let Some(Obj::Tuple(params)) = nested.storage().obj() {
                for p in params {
                    push_distinct(result, p)
                }
            }
        } else if matches!(item.storage().obj(), Some(Obj::Tuple(_) | Obj::List(_))) {
            if !seen.insert(item.id()) || seen.len() > 256 {
                return Err(err("RecursionError", "recursive generic arguments"));
            }
            for arg in self.collect_iter(item)? {
                self.parameters_of(&arg, result, seen)?;
            }
            seen.remove(&item.id());
        }
        Ok(())
    }
    pub fn alias_parameters(&mut self, alias: &V) -> Py {
        if let Some(value) = attr(alias, "__parameters__") {
            return Ok(value);
        }
        if self.parameter_stack.len() >= 256 || !self.parameter_stack.insert(alias.id()) {
            return Err(err("RecursionError", "recursive generic parameters"));
        }
        let result = self.discover_parameters(alias);
        self.parameter_stack.remove(&alias.id());
        result
    }
    fn discover_parameters(&mut self, alias: &V) -> Py {
        let mut parameters = Vec::new();
        let mut seen = HashSet::new();
        for arg in arguments(&field(alias, "__args__")?) {
            self.parameters_of(&arg, &mut parameters, &mut seen)?;
        }
        let result = V::tuple(parameters);
        alias.attrs().unwrap().put("__parameters__", result.clone());
        Ok(result)
    }
    fn unpack_alias_arguments(&mut self, key: &V) -> Py {
        let mut result = Vec::new();
        for item in arguments(key) {
            if item.class_name().is_none()
                && let Some(t) = self.get_optional(&item, "__typing_unpacked_tuple_args__")?
                && let Some(Obj::Tuple(values)) = t.obj()
                && values.last().is_none_or(|v| v.id() != abi::ELLIPSIS)
            {
                result.extend_from_slice(values);
                continue;
            }
            result.push(item);
        }
        Ok(V::tuple(result))
    }
    fn substitute_parameters(
        &mut self,
        old: &[V],
        params: &[V],
        args: &[V],
        depth: usize,
    ) -> Py<Vec<V>> {
        if depth > 256 {
            return Err(err("RecursionError", "recursive generic arguments"));
        }
        let mut out = vec![];
        for item in old {
            if item.class_name().is_some() {
                out.push(item.clone());
                continue;
            }
            if matches!(item.storage().obj(), Some(Obj::Tuple(_) | Obj::List(_))) {
                let nested = self.collect_iter(item)?;
                let values = self.substitute_parameters(&nested, params, args, depth + 1)?;
                out.push(if matches!(item.storage().obj(), Some(Obj::Tuple(_))) {
                    V::tuple(values)
                } else {
                    V::list(values)
                });
                continue;
            }
            let unpack = self
                .get_optional(item, "__typing_is_unpacked_typevartuple__")?
                .map(|v| self.truth(&v))
                .transpose()?
                .unwrap_or(false);
            let replacement = if let Some(hook) = self.get_optional(item, "__typing_subst__")? {
                let Some(i) = params.iter().position(|p| p.identical(item)) else {
                    return Err(ty(format!(
                        "argument {} with __typing_subst__ was not found in __parameters__",
                        self.repr(item)?
                    )));
                };
                self.call1(&hook, &args[i])?
            } else if let Some(sub) = self.get_optional(item, "__parameters__")?
                && let Some(Obj::Tuple(nested)) = sub.storage().obj()
                && !nested.is_empty()
            {
                let mut bound = Vec::new();
                for p in nested {
                    if let Some(i) = params.iter().position(|v| v.identical(p)) {
                        if (is_param(p, "TypeVarTuple")
                            || p.is_user() && self.special(p, "__iter__")?.is_some())
                            && let Some(Obj::Tuple(items)) = args[i].obj()
                        {
                            bound.extend_from_slice(items);
                        } else {
                            bound.push(args[i].clone())
                        }
                    } else {
                        bound.push(p.clone())
                    }
                }
                self.get_item(item, &V::tuple(bound))?
            } else {
                item.clone()
            };
            if unpack {
                let Some(Obj::Tuple(parts)) = replacement.obj() else {
                    return Err(ty(format!(
                        "Expected __typing_subst__ to return a tuple, got {}",
                        replacement.type_name()
                    )));
                };
                out.extend_from_slice(parts)
            } else {
                out.push(replacement)
            }
        }
        Ok(out)
    }
    pub fn specialize_alias(&mut self, alias: &V, key: &V) -> Py {
        let params = arguments(&self.alias_parameters(alias)?);
        if params.is_empty() {
            return Err(ty(format!(
                "{} is not a generic class",
                self.type_label(alias)?
            )));
        }
        let mut item = self.unpack_alias_arguments(key)?;
        for param in &params {
            if let Some(hook) = self
                .get_optional(param, "__typing_prepare_subst__")?
                .filter(|h| !h.is_none())
            {
                if !matches!(item.storage().obj(), Some(Obj::Tuple(_))) {
                    item = V::tuple(vec![item])
                }
                item = self.call(&hook, &[alias.clone(), item], &Kw::new())?;
            }
        }
        let args = arguments(&item);
        if args.len() != params.len() {
            let side = if args.len() > params.len() {
                "many"
            } else {
                "few"
            };
            return Err(ty(format!(
                "Too {side} arguments for {}; actual {}, expected {}",
                self.repr(alias)?,
                args.len(),
                params.len()
            )));
        }
        let old = arguments(&field(alias, "__args__")?);
        let values = self.substitute_parameters(&old, &params, &args, 0)?;
        if is_param(alias, "UnionType") {
            return self.union_items(&values);
        }
        let result = self.generic_alias(&field(alias, "__origin__")?, &V::tuple(values))?;
        if attr(alias, "__unpacked__").is_some_and(|v| v.identical(&V::TRUE)) {
            let it = self.iter(&result)?;
            return self.next(&it)?.ok_or_else(|| ty("expected unpacked alias"));
        }
        Ok(result)
    }
    pub fn alias_bases(&mut self, alias: &V, args: &[V], kw: &Kw) -> Py {
        no_kw("__mro_entries__", kw)?;
        arity("__mro_entries__", args, 1, 1)?;
        Ok(V::tuple(vec![field(alias, "__origin__")?]))
    }
    pub fn generic_alias(&mut self, origin: &V, k: &V) -> Py {
        let args = arguments(k);
        if origin.identical(&self.classes["UnionType"]) {
            return self.union_items(&args);
        }
        let attrs = V::dict();
        attrs.put("__origin__", origin.clone());
        attrs.put("__args__", V::tuple(args));
        attrs.put("__unpacked__", V::FALSE);
        Ok(record("GenericAlias", attrs))
    }
    pub fn alias_repr(&mut self, attrs: &V) -> Py<String> {
        let origin = attrs.attr("__origin__").unwrap_or_default();
        let name = self.type_label(&origin)?;
        let mut labels = vec![];
        for item in arguments(&attrs.attr("__args__").unwrap_or_default()) {
            labels.push(self.type_label(&item)?);
        }
        let rendered = if labels.is_empty() {
            "()".into()
        } else {
            labels.join(", ")
        };
        let star = if attrs
            .attr("__unpacked__")
            .is_some_and(|v| v.identical(&V::TRUE))
        {
            "*"
        } else {
            ""
        };
        Ok(format!("{star}{name}[{rendered}]"))
    }
    fn alias_contains(&mut self, items: &[V], x: &V, literal: bool) -> Py<bool> {
        for y in items {
            if (!literal || self.type_of(x)?.identical(&self.type_of(y)?))
                && self.same_or_equal(x, y)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
    pub fn union_items(&mut self, values: &[V]) -> Py {
        let mut items = vec![];
        let mut hashed: HashMap<i64, Vec<V>> = HashMap::new();
        let mut unhashable = Vec::new();
        for v in values {
            let parts = if is_param(v, "UnionType") {
                arguments(&field(v, "__args__")?)
            } else if v.is_none() {
                vec![self.classes["NoneType"].clone()]
            } else if v.text().is_some()
                && let Some(module) = self.modules.attr("typing")
            {
                let f = self.get_attr(&module, "ForwardRef")?;
                vec![self.call1(&f, v)?]
            } else {
                vec![v.clone()]
            };
            for k in parts {
                let bucket = match self.hash_value(&k) {
                    Ok(hash) => hashed.entry(hash).or_default(),
                    Err(e) if e.is_err("TypeError") => &mut unhashable,
                    Err(e) => return Err(e),
                };
                if !self.alias_contains(bucket, &k, false)? {
                    bucket.push(k.clone());
                    items.push(k);
                }
            }
        }
        if items.is_empty() {
            return Err(ty("Cannot take a Union of no types"));
        }
        if items.len() == 1 {
            return Ok(items.pop().unwrap());
        }
        let mut labels = vec![];
        for v in &items {
            labels.push(self.type_label(v)?)
        }
        let attrs = V::dict();
        if !unhashable.is_empty() {
            attrs.put("_unhashable", V::tuple(unhashable))
        }
        attrs.put("_display", V::str(labels.join(" | ")));
        attrs.put("__name__", V::str("Union"));
        attrs.put("__qualname__", V::str("Union"));
        attrs.put("__module__", V::str("typing"));
        attrs.put("__args__", V::tuple(items));
        attrs.put("__origin__", self.classes["UnionType"].clone());
        Ok(record("UnionType", attrs))
    }
    pub fn union_type(&mut self, a: &V, b: &V) -> Py {
        self.union_items(&[a.clone(), b.clone()])
    }

    pub fn aliases_equal(&mut self, a: &V, b: &V) -> Py<bool> {
        if !self.same_or_equal(&field(a, "__origin__")?, &field(b, "__origin__")?)? {
            return Ok(false);
        }
        let (left, right) = (field(a, "__args__")?, field(b, "__args__")?);
        let literal = attr(a, "_literal").is_some();
        if literal || is_param(a, "UnionType") {
            let xs = arguments(&left);
            let ys = arguments(&right);
            if xs.len() != ys.len() {
                return Ok(false);
            }
            for x in &xs {
                if !self.alias_contains(&ys, x, literal)? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        if !self.same_or_equal(
            &attr(a, "__unpacked__").unwrap_or_default(),
            &attr(b, "__unpacked__").unwrap_or_default(),
        )? {
            return Ok(false);
        }
        self.same_or_equal(&left, &right)
    }
    pub fn alias_hash(&mut self, x: &V) -> Py<i64> {
        if let Some(unhashable) = attr(x, "_unhashable") {
            let items = arguments(&unhashable);
            for member in &items {
                self.hash_value(member)?;
            }
            return Err(ty(format!(
                "union contains {} unhashable elements",
                items.len()
            )));
        }
        let args = field(x, "__args__")?;
        let literal = attr(x, "_literal").is_some();
        let args = if literal || is_param(x, "UnionType") {
            let mut hash = 0i64;
            for a in arguments(&args) {
                hash ^= self.hash_value(&a)?;
                if literal {
                    hash ^= self.hash_value(&self.type_of(&a)?)?.rotate_left(19)
                }
            }
            V::int(hash)
        } else {
            args
        };
        self.hash_value(&V::tuple(vec![field(x, "__origin__")?, args]))
    }
}
