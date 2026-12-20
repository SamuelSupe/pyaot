//! Pattern matching has stricter type gates than generic iteration. A mapping
//! pattern calls get(key, missing), never __missing__. A wildcard star need
//! not consume the rest of a (possibly enormous) sequence.
use super::*;

impl Vm {
    pub fn matches_collection(&self, subject: &V, mapping: bool) -> Py<bool> {
        if !subject.is_user() {
            return Ok(match subject.obj() {
                Some(Obj::Dict(..) | Obj::Proxy(_) | Obj::FrameLocals(_)) => mapping,
                Some(Obj::List(_) | Obj::Tuple(_) | Obj::Range(..) | Obj::Memory(_)) => !mapping,
                _ => false,
            });
        }
        let cls = self.type_of(subject)?;
        let Some(Obj::Class(info)) = cls.obj() else {
            return Ok(false);
        };
        let abc = self.modules.attr("collections.abc").and_then(|v| v.attrs());
        // A physical base earlier in the MRO takes priority. Virtual
        // registrations also affect subclasses created before registration.
        for base in std::iter::once(&cls).chain(info.mro.borrow().iter()) {
            let Some(Obj::Class(c)) = base.obj() else {
                continue;
            };
            if c.builtin {
                match c.name.as_str() {
                    "dict" | "frozendict" | "mappingproxy" => return Ok(mapping),
                    "list" | "tuple" | "range" | "memoryview" => return Ok(!mapping),
                    "str" | "bytes" | "bytearray" => return Ok(false),
                    _ => {}
                }
            }
            if let Some(ns) = &abc {
                for (name, is_map) in [
                    ("Mapping", true),
                    ("MutableMapping", true),
                    ("Sequence", false),
                    ("MutableSequence", false),
                ] {
                    if ns.attr(name).is_some_and(|v| v.identical(base)) {
                        return Ok(is_map == mapping);
                    }
                }
            }
            for (package, name) in [("collections", "deque"), ("array", "array")] {
                if self
                    .modules
                    .attr(package)
                    .and_then(|m| m.attrs()?.attr(name))
                    .is_some_and(|v| v.identical(base))
                {
                    return Ok(!mapping);
                }
            }
        }
        if let Some(ns) = abc {
            for (name, is_map) in [
                ("Mapping", true),
                ("MutableMapping", true),
                ("Sequence", false),
                ("MutableSequence", false),
            ] {
                if let Some(base) = ns.attr(name)
                    && self.public_subtype(&cls, &base)
                {
                    return Ok(is_map == mapping);
                }
            }
        }
        Ok(false)
    }
    pub fn pattern_length(&mut self, v: &V, required: usize, minimum: bool) -> Py<Option<usize>> {
        if !self.matches_collection(v, false)? {
            return Ok(None);
        }
        if minimum && required == 0 {
            return Ok(Some(0));
        }
        let len = self.length(v)?;
        Ok((len == required || minimum && len > required).then_some(len))
    }
    pub fn match_keys(&mut self, obj: &V, keys: &[V]) -> Py {
        if keys.is_empty() {
            return Ok(V::tuple(Vec::new()));
        }
        let get = self.get_attr(obj, "get")?;
        let missing = V::new(Obj::Sentinel("missing".into()));
        let seen = V::dict();
        let mut values = Vec::with_capacity(keys.len());
        for key in keys {
            if self.lookup(&seen, key)?.is_some() {
                return Err(value_error(format!(
                    "mapping pattern checks duplicate key ({})",
                    self.repr(key)?
                )));
            }
            self.put_item(&seen, key, &V::TRUE)?;
            let v = self.call(&get, &[key.clone(), missing.clone()], &Kw::new())?;
            if v.identical(&missing) {
                return Ok(V::END);
            }
            values.push(v);
        }
        Ok(V::tuple(values))
    }
}
