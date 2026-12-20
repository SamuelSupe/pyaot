use super::*;
use std::hash::{Hash, Hasher};

// Borrowed namespace lookup uses exactly the same hash as a string key.
struct Name<'a>(&'a str);
impl indexmap::Equivalent<Key> for Name<'_> {
    fn equivalent(&self, k: &Key) -> bool {
        matches!(k,Key::Str(s) if &**s==self.0)
    }
}
impl Hash for Name<'_> {
    fn hash<H: Hasher>(&self, h: &mut H) {
        0u8.hash(h);
        self.0.hash(h);
    }
}
impl Hash for Key {
    fn hash<H: Hasher>(&self, h: &mut H) {
        match self {
            Self::Str(s) => Name(s).hash(h),
            Self::Bytes(b) => {
                1u8.hash(h);
                b.hash(h)
            }
            Self::Small(i) => {
                2u8.hash(h);
                i.hash(h)
            }
            Self::Int(n) => {
                3u8.hash(h);
                n.hash(h)
            }
            Self::Float(x) => {
                4u8.hash(h);
                x.hash(h)
            }
            Self::Tuple(items) => {
                5u8.hash(h);
                items.hash(h)
            }
            Self::Complex(x, y) => {
                6u8.hash(h);
                x.hash(h);
                y.hash(h)
            }
            Self::Id(id) => {
                7u8.hash(h);
                id.hash(h)
            }
            Self::Custom(hash, id) => {
                8u8.hash(h);
                hash.hash(h);
                id.hash(h)
            }
        }
    }
}
impl Key {
    fn integral(n: BigInt) -> Self {
        n.to_i64().map_or(Self::Int(n), Self::Small)
    }
}
impl Map {
    pub fn len(&self) -> usize {
        self.pairs.borrow().len()
    }
    pub fn known_entries(&self) -> Vec<(Key, V, V)> {
        self.pairs
            .borrow()
            .iter()
            .map(|(key, (k, v))| (key.clone(), k.clone(), v.clone()))
            .collect()
    }
    pub fn snapshot(&self) -> Vec<(V, V)> {
        self.pairs.borrow().values().cloned().collect()
    }
    pub fn put(&self, key: Key, k: V, v: V) {
        if matches!(key, Key::Custom(..)) {
            self.custom.set(true);
        }
        let mut pairs = self.pairs.borrow_mut();
        if let Some(slot) = pairs.get_mut(&key) {
            slot.1 = v;
        } else {
            let idx = self.extent.get();
            if let Some(order) = self.order.borrow_mut().as_mut() {
                order.push(idx)
            }
            self.extent.set(idx + 1);
            pairs.insert(key, (k, v));
            self.changed();
        }
    }
    pub fn replace_from(&self, other: &Map) {
        self.pairs.replace(other.pairs.take());
        self.custom.set(other.custom.get());
        self.order.replace(other.order.take());
        self.extent.set(other.extent.replace(0));
        self.changed();
    }
    pub fn changed(&self) {
        self.epoch.set(self.epoch.get().wrapping_add(1));
        self.frozen_hash.set(None)
    }
    pub fn pop_last(&self) -> Option<(V, V)> {
        let (_, pair) = self.pairs.borrow_mut().pop()?;
        let end = self
            .order
            .borrow_mut()
            .as_mut()
            .and_then(Vec::pop)
            .unwrap_or_else(|| self.len());
        self.extent.set(end);
        self.changed();
        Some(pair)
    }
    pub fn cursor_index(&self, pos: &mut usize, reverse: bool) -> Option<usize> {
        if reverse && *pos > self.extent.get() {
            return None;
        }
        let order = self.order.borrow();
        let idx = if let Some(ids) = &*order {
            ids.partition_point(|&id| id < *pos)
        } else {
            *pos
        };
        let idx = if reverse { idx.checked_sub(1)? } else { idx };
        if idx >= self.len() {
            return None;
        }
        let id = order.as_ref().map_or(idx, |ids| ids[idx]);
        *pos = if reverse { id } else { id + 1 };
        Some(idx)
    }
    pub fn remove(&self, key: &Key) -> Option<V> {
        let (i, _, (_, v)) = self.pairs.borrow_mut().shift_remove_full(key)?;
        self.order
            .borrow_mut()
            .get_or_insert_with(|| (0..self.extent.get()).collect())
            .remove(i);
        self.changed();
        Some(v)
    }
    pub fn clear(&self) {
        self.pairs.borrow_mut().clear();
        self.custom.set(false);
        self.order.take();
        self.extent.set(0);
        self.changed();
    }
}
impl V {
    // Direct string-key operations are reserved for namespaces and kwargs.
    pub fn attr(&self, name: &str) -> Option<V> {
        let m = self.storage().map().ok()?;
        m.pairs.borrow().get(&Name(name)).map(|(_, v)| v.clone())
    }
    pub fn put(&self, name: &str, value: V) {
        let m = self.storage().map().expect("namespace must be a dict");
        if let Some(pair) = m.pairs.borrow_mut().get_mut(&Name(name)) {
            pair.1 = value;
            return;
        }
        let n: Rc<str> = Rc::from(name);
        m.put(Key::Str(n.clone()), V::new(Obj::Str(n.into())), value);
    }
    pub fn remove(&self, name: &str) -> Option<V> {
        self.storage().map().ok()?.remove(&Key::Str(Rc::from(name)))
    }
    pub fn copy_namespace(&self) -> Py {
        let out = V::dict();
        let m = self.map()?;
        let copy = out.map()?;
        copy.pairs.replace(m.pairs.borrow().clone());
        copy.extent.set(m.len());
        copy.custom.set(m.custom.get());
        Ok(out)
    }
    pub fn kw(&self) -> Py<Kw> {
        Kw::from_map(self.map()?)
    }
    pub fn from_kwargs(kw: &Kw) -> V {
        let d = V::dict();
        for (k, v) in kw {
            kw.write(&d, k, v)
        }
        d
    }
    pub fn frozen(&self) -> bool {
        matches!(self.obj(), Some(Obj::Dict(_, true) | Obj::Set(_, true)))
    }
}

impl Vm {
    pub fn intern_text(&self, key: &str, original: Option<&V>) -> V {
        let mut interned = self.interned.borrow_mut();
        if let Some(rc) = interned.get(key).and_then(std::rc::Weak::upgrade) {
            return V::from_rc(rc);
        }
        if interned.len() == interned.capacity() {
            interned.retain(|_, v| v.strong_count() != 0)
        }
        let text = original.cloned().unwrap_or_else(|| V::str(key));
        interned.insert(key.into(), text.downgrade());
        text
    }

    pub fn store_attribute(&mut self, attrs: &V, name: &str, value: &V) -> Py<()> {
        let m = attrs.storage().map()?;
        if m.custom.get() {
            let key = self.intern_text(name, None);
            self.put_item(attrs.storage(), &key, value)?;
            return Ok(());
        }
        if let Some((_, entry)) = m.pairs.borrow_mut().get_mut(&Name(name)) {
            *entry = value.clone();
            return Ok(());
        }
        let text = self.intern_text(name, None);
        let Some(Obj::Str(key)) = text.obj() else {
            unreachable!()
        };
        m.put(Key::Str(key.shared()), text, value.clone());
        Ok(())
    }

    pub fn key(&mut self, k: &V) -> Py<Key> {
        if let Some(i) = k.small() {
            return Ok(Key::Small(i));
        }
        if let Some(i) = k.integer() {
            return Ok(Key::integral(i));
        }
        // Nested immutable containers and callbacks can both reach key().
        // Bound this path independently of the native function call stack.
        if self.hash_depth + self.stack.len() > self.recursion_limit || self.stack_exhausted() {
            let action = match k.type_name().as_ref() {
                "tuple" => "while hashing a tuple",
                "frozendict" => "while hashing a frozendict",
                _ => "while hashing an object",
            };
            return Err(err(
                "RecursionError",
                format!("maximum recursion depth exceeded {action}"),
            ));
        }
        self.hash_depth += 1;
        let key = self.object_key(k);
        self.hash_depth -= 1;
        key
    }
    fn object_key(&mut self, k: &V) -> Py<Key> {
        Ok(match k.obj() {
            Some(Obj::Class(c)) if !c.meta.borrow().is_none() => {
                let metaclass = c.meta.borrow().clone();
                if let Some(hash) = self.class_lookup(&metaclass, "__hash__") {
                    if hash.is_none() {
                        return Err(ty(format!("unhashable type: '{}'", k.type_name())));
                    }
                    let bound = self.descriptor(hash, k, &metaclass)?;
                    let n = self
                        .call0(&bound)?
                        .storage()
                        .integer()
                        .ok_or_else(|| ty("__hash__ method should return an integer"))?;
                    Key::Custom(
                        fix_hash(n.to_i64().unwrap_or_else(|| integer_hash(&n))),
                        k.id(),
                    )
                } else {
                    Key::Id(k.id())
                }
            }
            Some(Obj::Bound(func, receiver)) => {
                // Native method handles are materialized on lookup. Equal lookups
                // must have the same hash even when the receiver is unhashable.
                let target = if let Some(Obj::Native(symbol)) = func.obj() {
                    self.native_descriptor(symbol.clone()).id()
                } else {
                    func.id()
                };
                Key::Custom(
                    fix_hash((target ^ receiver.id().rotate_left(21)) as i64),
                    k.id(),
                )
            }
            Some(Obj::Record { kind, .. }) if kind == "KeyWrapper" => {
                return Err(ty("unhashable type: 'functools.KeyWrapper'"));
            }
            Some(Obj::Pattern(p, attrs)) => {
                let mut state = std::collections::hash_map::DefaultHasher::new();
                p.words.hash(&mut state);
                p.flags.hash(&mut state);
                self.hash_value(&attrs.attr("pattern").unwrap_or_default())?
                    .hash(&mut state);
                Key::Custom(fix_hash(state.finish() as i64), k.id())
            }
            Some(Obj::Record { kind, .. })
                if matches!(kind.as_str(), "GenericAlias" | "UnionType") =>
            {
                Key::Custom(self.alias_hash(k)?, k.id())
            }
            Some(Obj::WeakRef(link)) if link.proxy.is_some() => {
                return Err(ty(format!("unhashable type: 'weakref.{}'", link.kind())));
            }
            Some(Obj::WeakRef(link)) => {
                let h = if let Some(hash) = link.hash.get() {
                    hash
                } else {
                    let target = link
                        .upgrade()
                        .ok_or_else(|| ty("weak object has gone away"))?;
                    let hash = self.hash_value(&target)?;
                    link.hash.set(Some(hash));
                    hash
                };
                Key::Custom(h, k.id())
            }
            Some(Obj::Float(x)) | Some(Obj::Complex(x, 0.0)) => {
                if x.is_nan() {
                    Key::Id(k.id())
                } else if x.fract() == 0.0 {
                    Key::integral(
                        BigInt::from_f64(*x).ok_or_else(|| value_error("invalid numeric key"))?,
                    )
                } else {
                    Key::Float(x.to_bits())
                }
            }
            Some(Obj::Complex(x, y)) if x.is_nan() || y.is_nan() => Key::Id(k.id()),
            Some(Obj::Complex(x, y)) => {
                Key::Complex(if *x == 0.0 { 0 } else { x.to_bits() }, y.to_bits())
            }
            Some(Obj::Str(s)) => Key::Str(s.shared()),
            Some(Obj::Bytes(b)) => Key::Bytes(b.clone()),
            Some(Obj::Memory(m)) => {
                let hash = if let Some(h) = m.cached_hash.get() {
                    h
                } else {
                    let h = key_hash(&Key::Bytes(m.hash_bytes(self)?.into()));
                    m.cached_hash.set(Some(h));
                    h
                };
                Key::Custom(hash, k.id())
            }
            Some(Obj::Slice(a, b, c)) => {
                let key = Key::Tuple(vec![self.key(a)?, self.key(b)?, self.key(c)?]);
                Key::Custom(key_hash(&key), k.id())
            }
            Some(Obj::Tuple(t)) => {
                if let Some(hash) = t.custom_hash.get() {
                    return Ok(Key::Custom(hash, k.id()));
                }
                let items = t.iter().map(|v| self.key(v)).collect::<Py<Vec<_>>>()?;
                let custom = items.iter().any(|k| matches!(k, Key::Custom(..)));
                let key = Key::Tuple(items);
                if custom {
                    let hash = key_hash(&key);
                    t.custom_hash.set(Some(hash));
                    Key::Custom(hash, k.id())
                } else {
                    key
                }
            }
            Some(Obj::Record { kind, .. }) if kind == "SimpleNamespace" => {
                return Err(ty("unhashable type: 'types.SimpleNamespace'"));
            }
            Some(Obj::FrameLocals(_)) => return Err(ty("unhashable type: 'FrameLocalsProxy'")),
            Some(Obj::Proxy(obj)) => return self.key(obj),
            Some(
                Obj::List(_)
                | Obj::View(_, View::Keys | View::Items, _)
                | Obj::Set(_, false)
                | Obj::Dict(_, false)
                | Obj::ByteArray(_),
            ) => return Err(ty(format!("unhashable type: '{}'", k.type_name()))),
            Some(Obj::Instance { class, .. }) => {
                let cls = class.borrow().clone();
                if let Some(hash) = self.class_lookup(&cls, "__hash__") {
                    if hash.is_none() {
                        return Err(ty(format!("unhashable type: '{}'", k.type_name())));
                    }
                    let bound = self.descriptor(hash, k, &cls)?;
                    let h = self
                        .call0(&bound)?
                        .storage()
                        .integer()
                        .ok_or_else(|| ty("__hash__ method should return an integer"))?;
                    let h = h.to_i64().unwrap_or_else(|| integer_hash(&h));
                    Key::Custom(fix_hash(h), k.id())
                } else if let Some(data) = k.payload() {
                    if matches!(data.obj(),Some(Obj::Float(x)) if x.is_nan())
                        || matches!(data.obj(),Some(Obj::Complex(x,y)) if x.is_nan()||y.is_nan())
                    {
                        return Ok(Key::Id(k.id()));
                    }
                    return self.key(data);
                } else {
                    Key::Id(k.id())
                }
            }
            Some(Obj::Set(m, true) | Obj::Dict(m, true)) => {
                if let Some(h) = m.frozen_hash.get() {
                    return Ok(Key::Custom(h, k.id()));
                }
                // frozendict is equal in hash to frozenset(fd.items()).
                // Mix each pair before the commutative combination to
                // distinguish different assignments of the same values.
                let mut hash = 0u64;
                for (key, _, value) in m.known_entries() {
                    let lane = if k.is_dict() {
                        key_hash(&Key::Tuple(vec![key, self.key(&value)?]))
                    } else {
                        key_hash(&key)
                    };
                    let x = lane as u64;
                    hash ^= ((x ^ 89_869_747) ^ (x << 16)).wrapping_mul(3_644_798_167);
                }
                hash ^= (m.len() as u64 + 1).wrapping_mul(1_927_868_237);
                hash ^= (hash >> 11) ^ (hash >> 25);
                hash = hash.wrapping_mul(69_069).wrapping_add(907_133_923);
                let h = if hash == u64::MAX {
                    590_923_713
                } else {
                    hash as i64
                };
                m.frozen_hash.set(Some(h));
                Key::Custom(h, k.id())
            }
            Some(Obj::Range(range)) => {
                let [start, stop, step] = range.as_ref();
                let len = super::sequence::range_len(start, stop, step);
                let mut keys = vec![Key::Int(len.clone())];
                if !len.is_zero() {
                    keys.push(Key::Int(start.clone()))
                }
                if len > BigInt::one() {
                    keys.push(Key::Int(step.clone()))
                }
                Key::Custom(hash_key(&Key::Tuple(keys)), k.id())
            }
            _ => Key::Id(k.id()),
        })
    }
    pub fn hash_value(&mut self, v: &V) -> Py<i64> {
        Ok(key_hash(&self.key(v)?))
    }
    // Comparisons may call Python methods that mutate the very mapping being
    // searched. Never hold a RefCell guard across such a call.
    pub fn resolve_key(&mut self, m: &Map, k: &V, key: Key) -> Py<Key> {
        let incoming_custom = matches!(key, Key::Custom(..));
        if m.custom.get() || incoming_custom {
            let h = key_hash(&key);
            for _ in 0..64 {
                let epoch = m.epoch.get();
                let candidates = m
                    .pairs
                    .borrow()
                    .iter()
                    .filter_map(|(key, (v, _))| {
                        if (incoming_custom || matches!(key, Key::Custom(..))) && key_hash(key) == h
                        {
                            Some((key.clone(), v.clone()))
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>();
                for (key, v) in candidates {
                    let eq = v.identical(k) || self.equal(&v, k)?;
                    // A callback can delete unrelated entries. Repeating an
                    // already successful comparison would run its effects twice.
                    if eq
                        && (epoch == m.epoch.get()
                            || m.pairs
                                .borrow()
                                .get(&key)
                                .is_some_and(|(old, _)| old.identical(&v)))
                    {
                        return Ok(key);
                    }
                    if epoch != m.epoch.get() {
                        break;
                    }
                }
                if epoch == m.epoch.get() {
                    return Ok(key);
                }
            }
            return Err(err(
                "RuntimeError",
                "dictionary mutated repeatedly during comparison",
            ));
        }
        Ok(key)
    }
    fn lookup_key(&mut self, obj: &V, k: &V, allow_set: bool) -> Py<Key> {
        let m = obj.map()?;
        let key = match self.key(k) {
            Ok(key) => key,
            Err(e)
                if e.is_err("TypeError")
                    && allow_set
                    && obj.is_set()
                    && matches!(k.storage().obj(), Some(Obj::Set(_, false))) =>
            {
                let frozen =
                    self.construct("frozenset", std::slice::from_ref(k.storage()), &Kw::new())?;
                let key = self.key(&frozen)?;
                return self.resolve_key(m, &frozen, key);
            }
            Err(e) if e.is_err("TypeError") => {
                let kind = k.type_name();
                let msg = e.fault().unwrap().first();
                if msg.text() == Some(&format!("unhashable type: '{kind}'")) {
                    let action = if obj.is_set() { "element" } else { "key" };
                    return Err(ty(format!(
                        "cannot use '{kind}' as a {} {action} (unhashable type: '{kind}')",
                        obj.type_name()
                    )));
                }
                return Err(e);
            }
            Err(e) => return Err(e),
        };
        self.resolve_key(m, k, key)
    }
    pub fn put_item(&mut self, obj: &V, k: &V, v: &V) -> Py {
        let m = obj.map()?;
        let key = self.lookup_key(obj, k, false)?;
        m.put(key, k.clone(), v.clone());
        ok()
    }
    pub fn map_default(&mut self, obj: &V, k: &V, default: &V) -> Py {
        let m = obj.map()?;
        let key = self.lookup_key(obj, k, false)?;
        if let Some((_, value)) = m.pairs.borrow().get(&key) {
            return Ok(value.clone());
        }
        m.put(key, k.clone(), default.clone());
        Ok(default.clone())
    }
    pub fn lookup(&mut self, obj: &V, k: &V) -> Py<Option<V>> {
        let m = obj.map()?;
        let key = self.lookup_key(obj, k, true)?;
        Ok(m.pairs.borrow().get(&key).map(|(_, v)| v.clone()))
    }
    pub fn remove_dead_ref(&mut self, obj: &V, k: &V) -> Py {
        if !matches!(obj.storage().obj(), Some(Obj::Dict(_, false))) {
            return Err(ty("expected a dict"));
        }
        let m = obj.map()?;
        // Resolve once. Equality callbacks can replace the mapping entry.
        let tag = self.lookup_key(obj, k, false)?;
        let Some((_, value)) = m.pairs.borrow().get(&tag).cloned() else {
            return ok();
        };
        let Some(Obj::WeakRef(link)) = value.storage().obj() else {
            return Err(ty("not a weakref"));
        };
        if link.upgrade().is_none() {
            m.remove(&tag);
        }
        ok()
    }
    pub fn remove_item(&mut self, obj: &V, k: &V) -> Py<Option<V>> {
        let m = obj.map()?;
        let key = self.lookup_key(obj, k, true)?;
        Ok(m.remove(&key))
    }
    pub fn mapping_fromkeys(&mut self, cls: &V, args: &[V], kw: &Kw) -> Py {
        arity("fromkeys", args, 1, 2)?;
        no_kw("fromkeys", kw)?;
        let source = &args[0];
        let none = V::NONE;
        let value = args.get(1).unwrap_or(&none);
        let initial = self.call0(cls)?;
        // A subclass can return an unrelated mapping from __new__. Never
        // write through a frozen result, even if it looks freshly allocated.
        let rebuild = initial.storage().frozen() && initial.storage().is_dict();
        let out = if rebuild {
            initial.storage().copy_namespace()?
        } else {
            initial
        };
        if out.is_dict() && out.map()?.len() == 0 && (source.is_set() || source.is_dict()) {
            for (key, k, _) in source.map()?.known_entries() {
                out.map()?.put(key, k, value.clone())
            }
        } else {
            let iter = self.iter(source)?;
            while let Some(k) = self.next(&iter)? {
                self.set_item(&out, &k, value)?;
            }
        }
        if rebuild {
            self.call1(cls, &out)
        } else {
            Ok(out)
        }
    }
    pub fn key_error(&self, k: &V) -> V {
        Fault::make("KeyError", V::NONE, vec![k.clone()])
    }
    pub fn update(&mut self, dest: &V, values: &V, kwargs: bool) -> Py {
        self.merge_entries(dest, values, kwargs, kwargs)
    }
    // Keep OrderedDict's key index independent from the base dict methods.
    // Resolve the key once, since both hashing and equality can run user code.
    pub fn ordered_change(&mut self, args: &[V], kw: &Kw) -> Py {
        arity("_ordered_change", args, 4, 5)?;
        no_kw("_ordered_change", kw)?;
        let (owner, links, k, op) = (&args[0], &args[1], &args[2], args[3].as_str()?);
        if ![owner, links]
            .iter()
            .all(|x| matches!(x.storage().obj(), Some(Obj::Dict(_, false))))
            || owner.storage().identical(links.storage())
        {
            return Err(ty("expected two distinct mutable dictionaries"));
        }
        let map = owner.map()?;
        let index = links.map()?;
        let key = self.lookup_key(owner, k, false)?;
        match op {
            "set" => {
                let value = args.get(4).ok_or_else(|| ty("missing value"))?;
                if !map.pairs.borrow().contains_key(&key) {
                    index.put(key.clone(), k.clone(), V::NONE);
                }
                map.put(key, k.clone(), value.clone());
                ok()
            }
            "pop" => {
                let Some(value) = map.remove(&key) else {
                    return args.get(4).cloned().ok_or_else(|| self.key_error(k));
                };
                index.remove(&key).ok_or_else(|| self.key_error(k))?;
                Ok(value)
            }
            "first" | "last" => {
                let from = map
                    .pairs
                    .borrow()
                    .get_index_of(&key)
                    .ok_or_else(|| self.key_error(k))?;
                let to = if op == "first" { 0 } else { map.len() - 1 };
                if from != to {
                    map.pairs.borrow_mut().move_index(from, to);
                    map.changed();
                }
                ok()
            }
            _ => Err(value_error("unknown ordered dictionary operation")),
        }
    }
    pub fn merge_entries(&mut self, dest: &V, values: &V, kwargs: bool, mappings_only: bool) -> Py {
        if (values.is_dict() || dest.is_set() && values.is_set()) && !dest.identical(values) {
            // Preserve stored hashes when copying a mapping. During a
            // comparison the source can be cleared by user code.
            let source = values.map()?;
            let epoch = source.epoch.get();
            let m = dest.map()?;
            let empty = m.len() == 0;
            for (key, k, v) in source.known_entries() {
                let resolved = if empty {
                    key
                } else {
                    self.resolve_key(m, &k, key)?
                };
                if kwargs && !empty && m.pairs.borrow().contains_key(&resolved) {
                    return Err(ty(format!(
                        "got multiple values for keyword argument '{}'",
                        k.as_str()?
                    )));
                }
                m.put(resolved, k, if dest.is_set() { V::NONE } else { v });
                if !dest.is_set() && epoch != source.epoch.get() {
                    return Err(err("RuntimeError", "dict mutated during update"));
                }
            }
        } else if dest.identical(values) && !kwargs {
            return ok();
        } else if dest.is_set() {
            let it = self.iter(values)?;
            while let Some(v) = self.next(&it)? {
                self.put_item(dest, &v, &V::NONE)?;
            }
        } else if let Some(method) = self.get_optional(values, "keys")? {
            let keys = self.call0(&method)?;
            for k in self.collect_iter(&keys)? {
                if kwargs && self.lookup(dest, &k)?.is_some() {
                    return Err(ty("duplicate keyword argument"));
                }
                let v = self.get_item(values, &k)?;
                self.put_item(dest, &k, &v)?;
            }
        } else {
            if mappings_only {
                let kind = values.type_name();
                return Err(ty(if kwargs {
                    format!("Value after ** must be a mapping, not {kind}")
                } else {
                    format!("'{kind}' object is not a mapping")
                }));
            }
            let it = self.iter(values)?;
            let mut i = 0;
            while let Some(pair) = self.next(&it)? {
                let pair = self.collect_iter(&pair).map_err(|e| {
                    if !e.is_err("TypeError") {
                        return e;
                    }
                    let fault = if e.fault().unwrap().first().text()
                        == Some(&format!("'{}' object is not iterable", pair.type_name()))
                    {
                        ty(format!("{} is not iterable", pair.type_name()))
                    } else {
                        e
                    };
                    let note = V::str(format!(
                        "Cannot convert dictionary update sequence element #{i} to a sequence"
                    ));
                    if let Some(attrs) = fault.attrs() {
                        let notes = attrs.attr("__notes__").unwrap_or_else(|| V::list(vec![]));
                        if let Ok(list) = notes.as_list() {
                            list.borrow_mut().push(note)
                        }
                        attrs.put("__notes__", notes);
                    }
                    fault
                })?;
                if pair.len() != 2 {
                    return Err(value_error(format!(
                        "dictionary update sequence element #{i} has length {}; 2 is required",
                        pair.len()
                    )));
                }
                self.put_item(dest, &pair[0], &pair[1])?;
                i += 1;
            }
        }
        ok()
    }
}
fn hash_key(k: &Key) -> i64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    k.hash(&mut h);
    h.finish() as i64
}

// Finite numbers hash as rationals modulo 2^61-1. Binary exponents can
// therefore be reduced modulo 61, including subnormals and negative powers.
const MODULUS: i64 = (1i64 << 61) - 1;
fn fix_hash(h: i64) -> i64 {
    if h == -1 { -2 } else { h }
}
fn integer_hash(i: &BigInt) -> i64 {
    fix_hash((i % MODULUS).to_i64().unwrap_or(0))
}
fn double_hash(bits: u64) -> i64 {
    let e = ((bits >> 52) & 2047) as i32;
    let fraction = bits & ((1u64 << 52) - 1);
    let positive = if e == 2047 {
        314159
    } else {
        let mantissa = if e == 0 {
            fraction
        } else {
            fraction | (1u64 << 52)
        };
        let exponent = e.max(1) - 1023 - 52;
        (((mantissa as u128) << exponent.rem_euclid(61)) % (MODULUS as u128)) as i64
    };
    fix_hash(if bits >> 63 == 0 { positive } else { -positive })
}
pub(super) fn identity_hash(v: &V) -> i64 {
    key_hash(&Key::Id(v.id()))
}
fn byte_hash(b: &[u8]) -> i64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    b.hash(&mut h);
    h.finish() as i64
}
fn key_hash(key: &Key) -> i64 {
    fix_hash(match key {
        Key::Custom(h, _) => *h,
        // Public hashes agree for ASCII text and bytes. The storage keys
        // remain distinct and keep their tagged representation.
        Key::Str(s) if s.is_ascii() => byte_hash(s.as_bytes()),
        Key::Bytes(b) => byte_hash(b),
        Key::Int(i) => integer_hash(i),
        Key::Small(n) => n % MODULUS,
        Key::Float(x) => double_hash(*x),
        Key::Complex(x, y) => {
            double_hash(*x).wrapping_add(1_000_003i64.wrapping_mul(double_hash(*y)))
        }
        Key::Tuple(items) => {
            // 64-bit tuple mixing used in CPython 3.15 (Objects/tupleobject.c).
            const P1: u64 = 11_400_714_785_074_694_791;
            const P2: u64 = 14_029_467_366_897_019_727;
            const P5: u64 = 2_870_177_450_012_600_261;
            let mut hash = P5;
            for item in items {
                let lane = key_hash(item) as u64;
                hash = hash
                    .wrapping_add(lane.wrapping_mul(P2))
                    .rotate_left(31)
                    .wrapping_mul(P1);
            }
            let value = hash.wrapping_add((items.len() as u64) ^ P5 ^ 3_527_539);
            if value == u64::MAX {
                1_546_275_796
            } else {
                value as i64
            }
        }
        k => hash_key(k),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_float_hash() {
        assert_eq!(double_hash(0.5f64.to_bits()), 1 << 60);
        assert_eq!(double_hash((-0.125f64).to_bits()), -(1 << 58));
        assert_eq!(double_hash(1e-30f64.to_bits()), 2266965721169862959);
        for n in [0, -1, 1, 7, i32::MAX as i64, -1 << 60] {
            assert_eq!(integer_hash(&n.into()), double_hash((n as f64).to_bits()));
        }
    }
}
