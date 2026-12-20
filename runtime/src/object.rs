use super::*;
mod abstracts;
mod creation;
mod functions;
mod mro;
pub(crate) mod namespaces;
mod native;
mod patterns;
mod property;
mod reduction;
mod slots;
mod supertype;

fn c3(bases: &[V]) -> Py<Vec<V>> {
    linearize(bases, &HashMap::new())
}
fn linearize(bases: &[V], overrides: &HashMap<u64, Vec<V>>) -> Py<Vec<V>> {
    let mut seqs = vec![];
    let mut seen = HashSet::new();
    for base in bases {
        let Some(Obj::Class(c)) = base.obj() else {
            return Err(ty("bases must be types"));
        };
        if !seen.insert(base.id()) {
            return Err(ty(format!("duplicate base class {}", c.name)));
        }
        let seq = if let Some(order) = overrides.get(&base.id()) {
            let mut seq = vec![base.clone()];
            seq.extend_from_slice(order);
            seq
        } else {
            c.full_order(base)
        };
        seqs.push(seq);
    }
    seqs.push(bases.to_vec());
    let mut order = vec![];
    loop {
        seqs.retain(|xs| !xs.is_empty());
        if seqs.is_empty() {
            return Ok(order);
        }
        let next = seqs
            .iter()
            .map(|xs| &xs[0])
            .find(|h| {
                seqs.iter()
                    .all(|ys| !ys[1..].iter().any(|y| y.identical(h)))
            })
            .cloned()
            .ok_or_else(|| {
                let mut names = Vec::new();
                for seq in &seqs {
                    let name = seq[0].class_name().unwrap_or("?");
                    if !names.contains(&name) {
                        names.push(name)
                    }
                }
                ty(format!(
                    "Cannot create a consistent method resolution order (MRO) for bases {}",
                    names.join(", ")
                ))
            })?;
        for xs in &mut seqs {
            if xs[0].identical(&next) {
                xs.remove(0);
            }
        }
        order.push(next);
    }
}
impl Vm {
    pub fn define_type(&mut self, name: &str, bases: &[&str], public: bool) {
        let bases = bases
            .iter()
            .map(|&s| self.classes[s].clone())
            .collect::<Vec<_>>();
        let mro = c3(&bases).expect("native class hierarchy");
        let cls = V::new(Obj::Class(Box::new(Class {
            name: name.into(),
            py_name: RefCell::new(V::str(name)),
            qualname: RefCell::new(V::str(name)),
            meta: RefCell::default(),
            has_finalizer: Cell::new(false),
            weak_refs: matches!(
                name,
                "GenericAlias" | "set" | "frozenset" | "partial" | "BytesIO" | "StringIO" | "Empty"
            ),
            has_dict: false,
            slots: 0,
            slot_names: vec![],
            attrs: V::dict(),
            base_tuple: RefCell::default(),
            bases: RefCell::new(bases),
            mro: RefCell::new(mro),
            mro_index: Cell::new(0),
            mro_epoch: Cell::new(1),
            mro_tuple: RefCell::default(),
            builtin: true,
            immutable: Cell::new(true),
        })));
        if matches!(name, "dict" | "list" | "bytearray" | "set") {
            cls.attrs().unwrap().put("__hash__", V::NONE);
        }
        self.classes.insert(name.into(), cls.clone());
        if public {
            self.builtins.put(name, cls);
        }
    }
    pub fn type_of(&self, x: &V) -> Py {
        match x.obj() {
            Some(Obj::Instance { class, .. }) => return Ok(class.borrow().clone()),
            Some(Obj::Module { class, .. }) if !class.borrow().is_none() => {
                return Ok(class.borrow().clone());
            }
            Some(Obj::Class(c)) if !c.meta.borrow().is_none() => {
                return Ok(c.meta.borrow().clone());
            }
            Some(Obj::Exception(e)) if !e.class.is_none() => return Ok(e.class.clone()),
            _ => {}
        }
        self.classes
            .get(x.type_name().as_ref())
            .or_else(|| self.classes.get("object"))
            .cloned()
            .ok_or_else(|| ty("unknown type"))
    }
    pub fn subtype(&self, a: &V, b: &V) -> bool {
        a.identical(b)
            || matches!(a.obj(),Some(Obj::Class(c)) if c.mro.borrow().iter().any(|v|v.identical(b)))
    }
    pub fn default_isinstance(&mut self, x: &V, cls: &V) -> Py<bool> {
        let actual = self.type_of(x)?;
        if self.subclass_protocol(&actual, cls)? {
            return Ok(true);
        }
        if let Some(target) = x.proxy_value()? {
            return self.isinstance(&target, cls);
        }
        if x.is_user()
            && (self.class_lookup(&actual, "__class__").is_some()
                || self.class_lookup(&actual, "__getattribute__").is_some())
            && let Some(apparent) = self.get_optional(x, "__class__")?
            && apparent.class_name().is_some()
            && !apparent.identical(&actual)
        {
            return self.subclass_protocol(&apparent, cls);
        }
        Ok(false)
    }
    pub fn class_lookup(&self, cls: &V, n: &str) -> Option<V> {
        let Obj::Class(c) = cls.obj()? else {
            return None;
        };
        let override_order;
        let stored;
        let mro = if c.mro_index.get() == 0 {
            if let Some(v) = c.attrs.attr(n) {
                return Some(v);
            }
            stored = c.mro.borrow();
            stored.as_slice()
        } else {
            override_order = c.full_order(cls);
            override_order.as_slice()
        };
        for (index, base) in mro.iter().enumerate() {
            if let Some(value) = base.attrs()?.attr(n) {
                // Native slots live outside __dict__. Do not let a mixin
                // later in the C3 order shadow an earlier built-in slot.
                if mro[..index].iter().any(|prior|matches!(prior.obj(),Some(Obj::Class(k)) if k.builtin&&self.has_base_entry(&k.name,n))){return None}
                return Some(value);
            }
        }
        None
    }
    pub fn descriptor(&mut self, value: V, obj: &V, owner: &V) -> Py {
        match value.obj() {
            Some(Obj::Native(n)) if !obj.is_none() && n.starts_with('@') => {
                Ok(V::bound(value, obj.clone()))
            }
            Some(Obj::Function(_) | Obj::Partial(..)) if !obj.is_none() => {
                Ok(V::bound(value, obj.clone()))
            }
            Some(Obj::Instance { class, .. })
                if !obj.is_none()
                    && matches!(value.storage().obj(), Some(Obj::Partial(_)))
                    && self.class_lookup(&class.borrow(), "__get__").is_none() =>
            {
                Ok(V::bound(value, obj.clone()))
            }
            Some(Obj::Static(f, _)) => Ok(f.clone()),
            Some(Obj::Member(..)) if !obj.is_none() => self.get_member(&value, obj),
            Some(Obj::ClassMethod(f, _)) => Ok(V::bound(f.clone(), owner.clone())),
            Some(Obj::Instance { .. })
                if let Some(get) = self.class_lookup(&self.type_of(&value)?, "__get__") =>
            {
                self.call(
                    &get,
                    &[value.clone(), obj.clone(), owner.clone()],
                    &Kw::new(),
                )
            }
            _ if matches!(value.storage().obj(), Some(Obj::Super(_))) => {
                self.bind_super(&value, obj)
            }
            _ if !obj.is_none() && matches!(value.storage().obj(), Some(Obj::Property(_))) => {
                self.property_call(&value, "__get__", std::slice::from_ref(obj), &Kw::new())
            }
            _ => Ok(value),
        }
    }
    pub fn static_attr(&self, args: &[V], kw: &Kw) -> Py {
        let [obj, attr, default] =
            named("getattr_static", args, kw, ["obj", "attr", "default"], 2)?;
        let obj = obj.unwrap();
        let name = attr.unwrap().as_str()?;
        let cls = self.type_of(obj)?;
        let class_value = self.class_lookup(&cls, name);
        if let Some(v) = &class_value
            && self.data_descriptor(v)
        {
            return Ok(v.clone());
        }
        if let Some(Obj::Class(c)) = obj.obj() {
            if let Some(v) = self.class_lookup(obj, name) {
                return Ok(v);
            }
            if c.builtin && self.type_method(&c.name, name) {
                return Ok(self.native_descriptor(format!("@{name}")));
            }
        } else if self
            .class_lookup(&cls, "__dict__")
            .is_none_or(|v| matches!(v.obj(), Some(Obj::Member(..))))
            && let Some(v) = obj.attrs().and_then(|ns| ns.attr(name))
        {
            return Ok(v);
        }
        if let Some(v) = class_value {
            return Ok(v);
        }
        if self.has_native_method(obj, name) {
            return Ok(self.native_descriptor(format!("@{name}")));
        }
        default.cloned().ok_or_else(|| err("AttributeError", name))
    }
    fn data_descriptor(&self, v: &V) -> bool {
        match v.obj() {
            Some(Obj::Member(..)) => true,
            _ if matches!(v.storage().obj(), Some(Obj::Property(_))) => true,
            Some(Obj::Instance { class, .. }) => {
                self.class_lookup(&class.borrow(), "__get__").is_some()
                    && (self.class_lookup(&class.borrow(), "__set__").is_some()
                        || self.class_lookup(&class.borrow(), "__delete__").is_some())
            }
            _ => false,
        }
    }
    /// Test for a binding descriptor without running it. An error hint
    /// about another protocol must not trigger a second protocol lookup.
    pub fn has_special_descriptor(&self, x: &V, n: &str) -> bool {
        let Ok(cls) = self.type_of(x) else {
            return false;
        };
        let Some(v) = self.class_lookup(&cls, n) else {
            return self.has_native_method(x, n);
        };
        match v.storage().obj() {
            Some(
                Obj::Function(_)
                | Obj::Partial(_)
                | Obj::Member(..)
                | Obj::Static(..)
                | Obj::ClassMethod(..)
                | Obj::Property(_)
                | Obj::Super(_),
            ) => true,
            Some(Obj::Native(name)) if name.starts_with('@') => true,
            _ => self
                .type_of(&v)
                .is_ok_and(|t| self.class_lookup(&t, "__get__").is_some()),
        }
    }
    pub fn special(&mut self, x: &V, n: &str) -> Py<Option<V>> {
        if let Some(target) = x.proxy_value()? {
            return self.special(&target, n);
        }
        if x.is_user() || x.fault().is_some() || x.class_name().is_some() {
            let cls = self.type_of(x)?;
            if let Some(attr) = self.class_lookup(&cls, n) {
                return self.descriptor(attr, x, &cls).map(Some);
            }
            if matches!(x.storage().obj(), Some(Obj::Future(_)))
                && matches!(n, "__await__" | "__iter__" | "__repr__")
            {
                return Ok(self.base_entry(&x.storage().type_name(), n, Some(x)));
            }
            if matches!(x.storage().obj(), Some(Obj::Property(_)))
                && self.type_method("property", n)
            {
                return Ok(self.base_entry("property", n, Some(x)));
            }
            return Ok(None);
        }
        if self.has_native_method(x, n) {
            return Ok(Some(V::builtin_method(n, x)));
        }
        Ok(None)
    }
    // Binary slots and truth testing allow a descriptor to decline binding.
    // Never swallow an AttributeError raised by the bound method itself.
    pub(crate) fn optional_special(&mut self, x: &V, n: &str) -> Py<Option<V>> {
        match self.special(x, n) {
            Err(e) if e.is_err("AttributeError") => Ok(None),
            other => other,
        }
    }
    pub fn dispatch_pair(
        &mut self,
        a: &V,
        b: &V,
        forward: &str,
        reflected: &str,
        comparison: bool,
    ) -> Py<Option<V>> {
        self.dispatch_binary(a, b, forward, reflected, comparison, None)
    }
    pub fn dispatch_binary(
        &mut self,
        a: &V,
        b: &V,
        forward: &str,
        reflected: &str,
        comparison: bool,
        modulus: Option<&V>,
    ) -> Py<Option<V>> {
        let left = self.type_of(a)?;
        let right = self.type_of(b)?;
        let same = left.identical(&right);
        let prefer_right = !same
            && self.subtype(&right, &left)
            && (comparison
                || match (
                    self.class_lookup(&left, reflected),
                    self.class_lookup(&right, reflected),
                ) {
                    (Some(f), Some(g)) => !f.identical(&g),
                    (None, Some(_)) => true,
                    _ => false,
                });
        for other in [prefer_right, !prefer_right] {
            if other && same && !comparison {
                continue;
            }
            let (x, y, n) = if other {
                (b, a, reflected)
            } else {
                (a, b, forward)
            };
            // Built-in text and byte formatting accept arbitrary objects.
            // Invoke the inherited slot here, after a strict subtype has
            // had priority but before an unrelated reflected method.
            if !other && n == "__mod__" && self.class_lookup(&left, n).is_none() {
                match x.storage().obj() {
                    Some(Obj::Str(fmt)) => return self.percent(fmt, y).map(|s| Some(V::str(s))),
                    Some(Obj::Bytes(_) | Obj::ByteArray(_)) => {
                        return self.byte_percent(x.storage(), y).map(Some);
                    }
                    _ => {}
                }
            }
            if !x.is_user() && x.class_name().is_none() {
                continue;
            }
            if let Some(method) = self.optional_special(x, n)? {
                let value = if let Some(m) = modulus {
                    self.call(&method, &[y.clone(), m.clone()], &Kw::new())?
                } else {
                    self.call1(&method, y)?
                };
                if !value.identical(&V::NOT_IMPL) {
                    return Ok(Some(value));
                }
            } else if comparison
                && other
                && prefer_right
                && matches!(
                    (x.storage().obj(), y.storage().obj()),
                    (Some(Obj::List(_)), Some(Obj::List(_)))
                        | (Some(Obj::Tuple(_)), Some(Obj::Tuple(_)))
                        | (Some(Obj::Dict(..)), Some(Obj::Dict(..)))
                )
            {
                // An inherited comparison slot on a strict container subtype
                // still runs first. The order is visible to element methods.
                let op = match n {
                    "__eq__" => "==",
                    "__ne__" => "!=",
                    "__gt__" => ">",
                    "__ge__" => ">=",
                    "__lt__" => "<",
                    _ => "<=",
                };
                if matches!(op, "==" | "!=") || !x.storage().is_dict() {
                    return self.compare(op, x.storage(), y.storage()).map(Some);
                }
            } else if n == "__ne__" && !x.inherits_value_comparison() {
                // object.__ne__ delegates to this operand's __eq__ before
                // the other operand's reflected comparison is considered.
                if let Some(eq) = self.optional_special(x, "__eq__")? {
                    let value = self.call1(&eq, y)?;
                    if !value.identical(&V::NOT_IMPL) {
                        return Ok(Some(V::bool(!self.truth(&value)?)));
                    }
                } else if x.identical(y) {
                    return Ok(Some(V::FALSE));
                }
            }
        }
        Ok(None)
    }
    pub fn get_optional(&mut self, v: &V, n: &str) -> Py<Option<V>> {
        match self.get_attr(v, n) {
            Ok(x) => Ok(Some(x)),
            Err(e) if e.is_err("AttributeError") => Ok(None),
            Err(e) => Err(e),
        }
    }
    pub fn has_attr(&mut self, v: &V, n: &str) -> Py<bool> {
        self.get_optional(v, n).map(|x| x.is_some())
    }
    pub fn get_attr(&mut self, x: &V, name: &str) -> Py {
        self.attribute_for_call(x, name, None)
    }
    pub fn attribute_for_call(&mut self, x: &V, name: &str, receiver: Option<&mut V>) -> Py {
        if let Some(target) = x.proxy_value()? {
            return self.get_attr(&target, name);
        }
        if matches!(x.storage().obj(), Some(Obj::Future(_))) && name.starts_with('_') {
            if name == "_asyncio_awaited_by" {
                return self.awaited_by(x);
            }
            if let Some(value) = self.future_field(x, name)? {
                return Ok(value);
            }
        }
        let res = if (x.is_user() || x.class_name().is_some() || x.fault().is_some())
            && let Some(get) = self.special(x, "__getattribute__")?
        {
            self.call1(&get, &V::str(name))
        } else {
            self.default_attribute(x, name, receiver)
        };
        match res {
            Err(e) if e.is_err("AttributeError") => {
                let getter = if x.is_user() || x.class_name().is_some() || x.fault().is_some() {
                    self.special(x, "__getattr__")?
                } else if let Some(Obj::Module { attrs, .. }) = x.obj() {
                    attrs.attr("__getattr__")
                } else {
                    None
                };
                let result = if let Some(get) = getter {
                    self.call1(&get, &V::str(name))
                } else {
                    Err(e)
                };
                if let Err(error) = &result
                    && error.is_err("AttributeError")
                {
                    let fields = error.fault().unwrap().members();
                    if fields.attr("name").is_none_or(|v| v.is_none()) {
                        fields.put("name", V::str(name));
                        fields.put("obj", x.clone());
                    }
                }
                result
            }
            r => r,
        }
    }
    // The solid base can follow a generic or a slotless mixin in the MRO.
    fn layout_base(bases: &[V]) -> Option<&V> {
        bases
            .iter()
            .find(|v| v.base_kind().is_some())
            .or_else(|| {
                bases
                    .iter()
                    .find(|v| matches!(v.obj(),Some(Obj::Class(c)) if c.slots>0))
            })
            .or_else(|| bases.first())
    }
    fn type_entry(&self, n: &str, receiver: &V, bound: bool) -> Option<V> {
        let method = match n {
            "__prepare__" => return Some(V::builtin_method("__prepare__", receiver)),
            "__new__" => return Some(V::native("@__type_new__")),
            "__repr__" => "__type_repr__",
            "__init__" => "__type_init__",
            "__call__" => "__type_call__",
            "__setattr__" => "__type_setattr__",
            "__delattr__" => "__type_delattr__",
            "mro" | "__getattribute__" | "__instancecheck__" | "__subclasscheck__" | "__or__"
            | "__ror__" => n,
            _ => return None,
        };
        Some(if bound {
            V::builtin_method(method, receiver)
        } else {
            V::native(format!("@{method}"))
        })
    }
    pub fn default_get(&mut self, x: &V, n: &str) -> Py {
        self.default_attribute(x, n, None)
    }
    fn default_attribute(&mut self, x: &V, n: &str, receiver: Option<&mut V>) -> Py {
        if let Some(Obj::Super(state)) = x.storage().obj()
            && let Some(value) = self.super_get(state, n)?
        {
            return Ok(value);
        }
        if x.identical(&self.no_default) {
            if n == "__module__" {
                return Ok(V::str("typing"));
            }
            if n == "__doc__" {
                return Ok(V::str("The type of the NoDefault singleton."));
            }
        }
        if let Some(Obj::Record { kind, attrs }) = x.obj() {
            if kind == "GenericAlias"
                && !matches!(
                    n,
                    "__origin__"
                        | "__args__"
                        | "__unpacked__"
                        | "__parameters__"
                        | "__mro_entries__"
                        | "__reduce__"
                        | "__reduce_ex__"
                        | "__copy__"
                        | "__deepcopy__"
                        | "__typing_unpacked_tuple_args__"
                        | "__class__"
                        | "__bases__"
                )
                && let Some(origin) = attrs.attr("__origin__")
            {
                return self.get_attr(&origin, n);
            }
            if n == "__parameters__" && matches!(kind.as_str(), "GenericAlias" | "UnionType") {
                return self.alias_parameters(x);
            }
            if n == "__typing_unpacked_tuple_args__" && kind == "GenericAlias" {
                if attrs
                    .attr("__unpacked__")
                    .is_some_and(|s| s.identical(&V::TRUE))
                    && attrs
                        .attr("__origin__")
                        .is_some_and(|v| v.identical(&self.classes["tuple"]))
                {
                    return Ok(attrs.attr("__args__").unwrap_or_default());
                }
                return ok();
            }
        }
        if matches!(x.obj(),Some(Obj::Record{kind,..}) if kind=="frame")
            && let Some(value) = self.active_frame_attr(x, n)?
        {
            return Ok(value);
        }
        if let Some(Obj::Record { kind, attrs }) = x.obj()
            && kind == "ParamSpec"
            && matches!(n, "args" | "kwargs")
        {
            let info = V::dict();
            info.put("__origin__", x.clone());
            info.put(
                "_display",
                V::str(format!("{}.{n}", attrs.attr("__name__").unwrap().as_str()?)),
            );
            return Ok(V::new(Obj::Record {
                kind: if n == "args" {
                    "ParamSpecArgs"
                } else {
                    "ParamSpecKwargs"
                }
                .into(),
                attrs: info,
            }));
        }
        if n == "__init__"
            && matches!(x.obj(),Some(Obj::WeakRef(r)) if r.proxy.is_none())
            && let Some(entry) = self.base_entry("ReferenceType", n, Some(x))
        {
            return Ok(entry);
        }
        if n == "__callback__"
            && let Some(Obj::WeakRef(r)) = x.storage().obj()
        {
            return Ok(r.callback.borrow().clone());
        }
        if n == "__weakref__" && x.is_user() && gc::weak::supported(x) {
            return Ok(gc::weak::refs(x).into_iter().next().unwrap_or_default());
        }
        if n == "__class__" {
            let cls = self.type_of(x)?;
            if let Some(d) = self.class_lookup(&cls, n) {
                return self.descriptor(d, x, &cls);
            }
            return Ok(cls);
        }
        if let Some(Obj::Memory(m)) = x.obj()
            && let Some(v) = m.attribute(n)?
        {
            return Ok(v);
        }
        if n == "cell_contents" && matches!(x.obj(), Some(Obj::Cell(_))) {
            return x.cell_value().ok_or_else(|| value_error("Cell is empty"));
        }
        if n == "resolve" && matches!(x.obj(), Some(Obj::Lazy(..))) {
            return Ok(V::builtin_method(n, x));
        }
        if matches!(n, "replace" | "co_lines" | "co_positions" | "co_branches")
            && matches!(x.obj(), Some(Obj::Code { .. }))
        {
            return Ok(V::builtin_method(n, x));
        }
        if let Some(Obj::Generator(g)) = x.obj()
            && let Some(value) = self.generator_attribute(x, g, n)?
        {
            return Ok(value);
        }
        if let Some(Obj::Function(f)) = x.obj()
            && let Some(value) = self.function_attribute(f, n)?
        {
            return Ok(value);
        }
        if n == "__annotate__"
            && let Some(Obj::Class(c)) = x.obj()
            && !c.builtin
        {
            if let Some(hook) = c
                .attrs
                .attr("__annotate__")
                .or_else(|| c.attrs.attr("__annotate_func__"))
            {
                return self.descriptor(hook, &V::NONE, x);
            }
            c.attrs.put("__annotate_func__", V::NONE);
            return Ok(V::NONE);
        }
        if n == "__annotations__" && matches!(x.obj(), Some(Obj::Class(_) | Obj::Module { .. })) {
            let attrs = x.attrs().unwrap();
            if let Some(Obj::Class(c)) = x.obj() {
                if c.builtin {
                    return Err(attr_error(x, n));
                }
                if let Some(d) = attrs
                    .attr(n)
                    .or_else(|| attrs.attr("__annotations_cache__"))
                {
                    return self.descriptor(d, &V::NONE, x);
                }
                let annotate = self.get_attr(x, "__annotate__")?;
                let d = if annotate.is_none() {
                    V::dict()
                } else {
                    self.evaluate_annotations(&annotate)?
                };
                // The result cache is class metadata, invisible to instance lookup.
                attrs.put("__annotations_cache__", d.clone());
                return Ok(d);
            }
            if let Some(d) = attrs.attr(n) {
                if d.is_dict() {
                    return self.resolve_annotations(&d);
                }
                return Ok(d);
            }
            // During circular import a later statement can still add names.
            // Return a snapshot without freezing the first partial result.
            let initializing = if let Some(spec) = attrs.attr("__spec__").filter(|v| !v.is_none()) {
                let flag = self
                    .get_optional(&spec, "_initializing")?
                    .unwrap_or_default();
                self.truth(&flag)?
            } else {
                false
            };
            let hook = attrs.attr("__annotate__").unwrap_or_default();
            let d = if !hook.is_none()
                && self
                    .builtin_call("callable", std::slice::from_ref(&hook), &Kw::new())?
                    .identical(&V::TRUE)
            {
                self.evaluate_annotations(&hook)?
            } else {
                V::dict()
            };
            if !initializing {
                attrs.put(n, d.clone());
            }
            return Ok(d);
        }
        if let Some(attrs) = x.attrs()
            && let Some(value) = attrs.attr(n)
            && let Some(Obj::Deferred(f)) = value.obj()
        {
            let resolved = self.call0(f)?;
            attrs.put(n, resolved.clone());
            return Ok(resolved);
        }
        if n == "__dict__" && x.is_user() {
            let cls = self.type_of(x)?;
            if let Some(d) = self.class_lookup(&cls, n)
                && (self.data_descriptor(&d) || x.attrs().is_none_or(|ns| ns.attr(n).is_none()))
            {
                return self.descriptor(d, x, &cls);
            }
        }
        if n == "__dict__"
            && x.allows_dict()
            && !x.readonly_metadata()
            && let Some(attrs) = x.expose_attrs()
        {
            return Ok(if x.class_name().is_some() {
                V::new(Obj::Proxy(self.reflected_attrs(x)))
            } else {
                attrs.clone()
            });
        }
        if !x.is_user()
            && x.class_name().is_none()
            && matches!(
                n,
                "fromkeys"
                    | "fromhex"
                    | "from_bytes"
                    | "maketrans"
                    | "from_number"
                    | "__getformat__"
                    | "_from_flags"
            )
        {
            let cls = self.type_of(x)?;
            if let Some(value) = self.class_lookup(&cls, n) {
                return self.descriptor(value, x, &cls);
            }
        }
        if n == "mapping"
            && let Some(Obj::View(d, _, _)) = x.obj()
        {
            return Ok(V::new(Obj::Proxy(d.clone())));
        }
        if matches!(n, "__subclasshook__" | "__init_subclass__")
            && x.class_name().is_none()
            && !x.is_user()
        {
            return self.get_attr(&self.type_of(x)?, n);
        }
        if n == "__class_getitem__"
            && x.class_name().is_none()
            && let Some(method) = self.class_lookup(&self.type_of(x)?, n)
        {
            return self.descriptor(method, x, &self.type_of(x)?);
        }
        match x.obj() {
            Some(Obj::Class(c)) => {
                match n {
                    "__name__" => return Ok(c.py_name.borrow().clone()),
                    "__bases__" => {
                        return Ok(if c.base_tuple.borrow().is_none() {
                            V::tuple(c.bases.borrow().clone())
                        } else {
                            c.base_tuple.borrow().clone()
                        });
                    }
                    "__base__" => {
                        return Ok(Self::layout_base(&c.bases.borrow())
                            .cloned()
                            .unwrap_or_default());
                    }
                    "__mro__" if c.mro_epoch.get() == 0 => return ok(),
                    "__mro__" => {
                        if c.mro_tuple.borrow().is_none() {
                            c.cache_order(x)
                        }
                        return Ok(c.mro_tuple.borrow().clone());
                    }
                    "__basicsize__" => return Ok(V::int(std::mem::size_of::<Obj>() as i64)),
                    "__abstractmethods__" => {
                        return c.attrs.attr(n).ok_or_else(|| attr_error(x, n));
                    }
                    "__flags__" => {
                        let abc = self
                            .class_lookup(x, "__abc_tpflags__")
                            .and_then(|v| v.as_i64().ok())
                            .unwrap_or(0);
                        let flags = match x.base_kind().as_deref() {
                            Some("tuple" | "list") => 32,
                            Some("dict" | "frozendict") => 64,
                            _ => abc & 96,
                        };
                        let gc = if c.builtin && c.name == "sentinel" {
                            1 << 14
                        } else {
                            0
                        };
                        let abstract_flag = if c
                            .attrs
                            .attr("__abstractmethods__")
                            .is_some_and(|a| a.is_set() && a.map().is_ok_and(|m| m.len() != 0))
                        {
                            1 << 20
                        } else {
                            0
                        };
                        return Ok(V::int(
                            flags
                                | gc
                                | abstract_flag
                                | if c.builtin { 0 } else { 512 }
                                | if c.immutable.get() { 256 } else { 0 },
                        ));
                    }
                    "__itemsize__" => {
                        return Ok(V::int(match c.name.as_str() {
                            "tuple" => std::mem::size_of::<V>() as i64,
                            "bytes" => 1,
                            "int" => 4,
                            _ => 0,
                        }));
                    }
                    "__type_params__" => {
                        return Ok(c.attrs.attr(n).unwrap_or_else(|| V::tuple(Vec::new())));
                    }
                    "__module__" if c.builtin => {
                        return Ok(c.attrs.attr(n).unwrap_or_else(|| V::str("builtins")));
                    }
                    "__qualname__" => return Ok(c.qualname.borrow().clone()),
                    "__text_signature__" if c.builtin => {
                        return Ok(self
                            .native_signature(&c.name)
                            .map(V::str)
                            .unwrap_or_default());
                    }
                    "__text_signature__" if self.class_lookup(&c.meta.borrow(), n).is_none() => {
                        let doc = c.attrs.attr("__doc__").unwrap_or_default();
                        let sig = doc
                            .text()
                            .and_then(|s| s.strip_prefix(c.py_name.borrow().text()?))
                            .and_then(|s| s.split_once("\n--\n\n"))
                            .map(|(args, _)| args)
                            .filter(|s| s.starts_with('(') && s.ends_with(')'));
                        return Ok(sig.map(V::str).unwrap_or_default());
                    }
                    "__instancecheck__" | "__subclasscheck__"
                        if self.subtype(x, &self.classes["type"])
                            && self.class_lookup(x, n).is_none() =>
                    {
                        return Ok(self.native_descriptor(format!("@{n}")));
                    }
                    "__instancecheck__" | "__subclasscheck__"
                        if self.class_lookup(x, n).is_none()
                            && self.class_lookup(&c.meta.borrow(), n).is_none() =>
                    {
                        return Ok(V::builtin_method(n, x));
                    }
                    "mro" | "__subclasses__"
                        if self.subtype(x, &self.classes["type"])
                            && self.class_lookup(x, n).is_none() =>
                    {
                        return Ok(self.native_descriptor(format!("@{n}")));
                    }
                    "mro" | "__subclasses__" | "__subclasshook__"
                        if self.class_lookup(x, n).is_none()
                            && self.class_lookup(&c.meta.borrow(), n).is_none() =>
                    {
                        return Ok(V::builtin_method(n, x));
                    }
                    _ => {}
                }
                let meta = self.type_of(x)?;
                let meta_attr = self.class_lookup(&meta, n);
                if let Some(value) = &meta_attr
                    && self.data_descriptor(value)
                {
                    return self.descriptor(value.clone(), x, &meta);
                }
                if let Some(v) = self.class_lookup(x, n) {
                    return self.descriptor(v, &V::NONE, x);
                }
                // A non-data metaclass descriptor is the last resort. Inherited
                // native methods have priority just like class-dict entries.
                if let Some(value) = meta_attr {
                    if let Some(kind) = x.base_kind()
                        && let Some(entry) = self.base_entry(&kind, n, None)
                    {
                        return Ok(entry);
                    }
                    if self.type_method("object", n) && n != "__init_subclass__" {
                        return Ok(self.native_descriptor(format!("@{n}")));
                    }
                    return self.descriptor(value, x, &meta);
                }
                if self.subtype(x, &self.classes["BaseException"])
                    && let Some(v) = self.exception_entry(x, n, None)
                {
                    return Ok(v);
                }
                if n == "register"
                    && (self.class_lookup(&meta, "_abc_meta").is_some()
                        || c.attrs.attr("_is_abc").is_some())
                {
                    return Ok(V::builtin_method("__abc_register", x));
                }
                if self.subtype(x, &self.classes["type"])
                    && let Some(target) = self.type_entry(n, x, false)
                {
                    return Ok(target);
                }
                if n == "__call__"
                    && self.class_lookup(&meta, n).is_none()
                    && let Some(method) = self.type_entry(n, x, true)
                {
                    return Ok(method);
                }
                if n == "__init_subclass__" {
                    return Ok(V::builtin_method(n, x));
                }
                if c.builtin
                    && matches!(
                        c.name.as_str(),
                        "bool" | "NoneType" | "NotImplementedType" | "ellipsis"
                    )
                    && n == "__new__"
                {
                    return Ok(self.native_descriptor(format!("@base:{}:__new__", c.name)));
                }
                if let Some(kind) = x.base_kind()
                    && let Some(entry) = self.base_entry(&kind, n, None)
                {
                    return Ok(entry);
                }
                if c.builtin
                    && c.name == "range"
                    && let Some(entry) = self.base_entry("range", n, None)
                {
                    return Ok(entry);
                }
                if c.builtin && self.type_method(&c.name, n) {
                    return Ok(self.native_descriptor(format!("@{n}")));
                }
                if (!c.builtin || n != "__repr__") && self.type_method("object", n) {
                    return Ok(self.native_descriptor(format!("@{n}")));
                }
                if matches!(n, "__or__" | "__ror__")
                    && let Some(v) = self.type_entry(n, x, true)
                {
                    return Ok(v);
                }
                if n == "__repr__" {
                    let kind = if c.builtin { &*c.name } else { "object" };
                    let kind = if kind.starts_with("odict_") {
                        &kind[1..]
                    } else {
                        kind
                    };
                    if kind == "object" {
                        return Ok(self.native_descriptor("@__repr__".into()));
                    }
                    return Ok(self.native_descriptor(format!("@base:{kind}:__repr__")));
                }
            }
            Some(Obj::Instance { .. } | Obj::Exception(_)) => {
                let cls = self.type_of(x)?;
                let desc = self.class_lookup(&cls, n);
                if let Some(v) = &desc
                    && self.data_descriptor(v)
                {
                    return self.descriptor(v.clone(), x, &cls);
                }
                if let Some(a) = x.attrs() {
                    let item = if a.map()?.custom.get() {
                        self.lookup(&a, &V::str(n))?
                    } else {
                        a.attr(n)
                    };
                    if let Some(v) = item {
                        return Ok(v);
                    }
                }
                if let Some(v) = desc {
                    // Only split a plain function found on the class. A function
                    // returned by __getattribute__, a descriptor or the instance
                    // dictionary is the final callable and needs no extra self.
                    if matches!(v.obj(), Some(Obj::Function(_)))
                        && let Some(slot) = receiver
                    {
                        *slot = x.clone();
                        return Ok(v);
                    }
                    return self.descriptor(v, x, &cls);
                }
                if matches!(n, "__subclasshook__" | "__init_subclass__") {
                    return Ok(V::builtin_method(n, &cls));
                }
                if matches!(n, "__getstate__" | "__reduce__" | "__reduce_ex__") {
                    return Ok(V::builtin_method(n, x));
                }
                if let Some(data) = x.payload() {
                    if let Some(entry) = self.base_entry(&data.type_name(), n, Some(x)) {
                        return Ok(entry);
                    }
                    return self.default_get(data, n);
                }
                if x.fault().is_some()
                    && let Some(v) = self.exception_entry(&cls, n, Some(x))
                {
                    return Ok(v);
                }
            }
            Some(Obj::Property(fields))
                if matches!(
                    n,
                    "__doc__" | "__name__" | "fget" | "fset" | "fdel" | "__isabstractmethod__"
                ) =>
            {
                return self.property_attribute(x, fields, n);
            }
            Some(Obj::ClassMethod(f, attrs) | Obj::Static(f, attrs)) => match n {
                "__func__" | "__wrapped__" => return Ok(f.clone()),
                "__annotate__" | "__annotations__" => {
                    if let Some(value) = attrs.attr(n) {
                        return Ok(value);
                    }
                    let value = self.get_attr(f, n)?;
                    attrs.put(n, value.clone());
                    return Ok(value);
                }
                "__isabstractmethod__" => {
                    let value = self.get_optional(f, n)?.unwrap_or_default();
                    return Ok(V::bool(self.truth(&value)?));
                }
                "__doc__" | "__module__" | "__qualname__" | "__name__"
                    if matches!(f.obj(), Some(Obj::Native(_))) && attrs.attr(n).is_none() =>
                {
                    return self.get_attr(f, n);
                }
                _ => {}
            },
            Some(Obj::Member(owner, key, _)) => match n {
                "__doc__"
                    if matches!(
                        owner.class_name(),
                        Some("coroutine" | "generator" | "async_generator")
                    ) =>
                {
                    let field = if key == "__qualname__" {
                        "Qualified name"
                    } else {
                        "Name"
                    };
                    return Ok(V::str(format!(
                        "{field} of the {}.",
                        owner.class_name().unwrap()
                    )));
                }
                "__name__" => return Ok(V::str(key)),
                "__objclass__" => return Ok(owner.clone()),
                "__qualname__" => {
                    return Ok(V::str(format!(
                        "{}.{key}",
                        self.get_attr(owner, "__qualname__")?.as_str()?
                    )));
                }
                "__get__" | "__set__" | "__delete__" => return Ok(V::builtin_method(n, x)),
                _ => {}
            },
            Some(Obj::Partial(state)) => match n {
                "func" => return Ok(state.borrow().func.clone()),
                "args" => return Ok(state.borrow().args.clone()),
                "keywords" => return Ok(state.borrow().keywords.clone()),
                _ => {}
            },
            Some(Obj::Sentinel(label)) if label == "Placeholder" && n == "__module__" => {
                return Ok(V::str("functools"));
            }
            Some(Obj::Bound(f, v)) => match n {
                "__text_signature__"
                    if let Some(Obj::Native(s)) = f.obj()
                        && s.starts_with('@')
                        && !s.contains(':') =>
                {
                    let kind = if let Some(k) = v.class_name() {
                        k.to_owned()
                    } else {
                        v.storage().type_name().into_owned()
                    };
                    let full = format!("@base:{kind}:{}", &s[1..]);
                    return Ok(self
                        .native_signature(&full)
                        .or_else(|| self.native_signature(s))
                        .map(V::str)
                        .unwrap_or_default());
                }
                "__get__" if !matches!(f.obj(), Some(Obj::Native(_))) => {
                    return Ok(V::builtin_method(n, x));
                }
                "__module__" if matches!(f.obj(),Some(Obj::Native(s)) if s.starts_with('@')) => {
                    return ok();
                }
                "__qualname__" if matches!(f.obj(),Some(Obj::Native(name)) if name.starts_with('@')) =>
                {
                    let owner = if v.class_name().is_some() {
                        v.clone()
                    } else {
                        self.type_of(v)?
                    };
                    let name = self.get_attr(f, "__name__")?;
                    return Ok(V::str(format!(
                        "{}.{}",
                        self.get_attr(&owner, "__qualname__")?.as_str()?,
                        name.as_str()?
                    )));
                }
                "__call__" | "__reduce__" | "__reduce_ex__" | "__getstate__" => {
                    return Ok(V::builtin_method(n, x));
                }
                "__self__" => return Ok(v.clone()),
                "__func__" => return Ok(f.clone()),
                _ => return self.get_attr(f, n),
            },
            Some(Obj::Native(s)) => match n {
                "__self__"
                    if let Some((owner, "__new__")) = native::slot_owner(s)
                        && let Some(cls) = self.classes.get(owner) =>
                {
                    return Ok(cls.clone());
                }
                "__objclass__"
                    if let Some((owner, name)) = native::slot_owner(s)
                        && name != "__new__"
                        && let Some(cls) = self.classes.get(owner) =>
                {
                    return Ok(cls.clone());
                }
                "__module__" if let Some((_, "__new__")) = native::slot_owner(s) => return ok(),
                "__name__" if s == "@__type_new__" => return Ok(V::str("__new__")),
                "__get__"
                    if s.starts_with('@') && x.type_name() != "builtin_function_or_method" =>
                {
                    return Ok(V::builtin_method("__get__", x));
                }
                "__qualname__"
                    if matches!(
                        s.as_str(),
                        "str.maketrans"
                            | "bytes.maketrans"
                            | "bytearray.maketrans"
                            | "float.__getformat__"
                            | "memoryview._from_flags"
                    ) =>
                {
                    return Ok(V::str(s));
                }
                "__qualname__" if let Some((owner, name)) = native::slot_owner(s) => {
                    return Ok(V::str(format!("{owner}.{name}")));
                }
                "__name__" | "__qualname__" => {
                    return Ok(V::str(
                        s.rsplit(['.', ':']).next().unwrap().trim_start_matches('@'),
                    ));
                }
                "__doc__" => {
                    if let Some(doc) = self.native_doc(s) {
                        return Ok(V::str(doc));
                    }
                }
                "__text_signature__" => {
                    return Ok(self.native_signature(s).map(V::str).unwrap_or_default());
                }
                "__module__" if s.starts_with('@') => return Err(attr_error(x, n)),
                "__module__"
                    if matches!(
                        s.as_str(),
                        "str.maketrans"
                            | "bytes.maketrans"
                            | "bytearray.maketrans"
                            | "memoryview._from_flags"
                    ) =>
                {
                    return Ok(V::str("builtins"));
                }
                "__module__" if s == "float.__getformat__" => return ok(),
                "__module__" => {
                    return Ok(V::str(s.rsplit_once('.').map_or("builtins", |(m, _)| m)));
                }
                "__self__" if !s.starts_with('@') => {
                    let module = s.rsplit_once('.').map_or("builtins", |(m, _)| m);
                    return Ok(self.modules.attr(module).unwrap_or_default());
                }
                _ => {}
            },
            Some(Obj::Range(range)) => {
                let [a, b, c] = range.as_ref();
                match n {
                    "start" => return Ok(V::big(a.clone())),
                    "stop" => return Ok(V::big(b.clone())),
                    "step" => return Ok(V::big(c.clone())),
                    _ => {}
                }
            }
            Some(Obj::Slice(a, b, c)) => match n {
                "start" => return Ok(a.clone()),
                "stop" => return Ok(b.clone()),
                "step" => return Ok(c.clone()),
                _ => {}
            },
            Some(Obj::Complex(a, b)) => match n {
                "real" => return Ok(V::float(*a)),
                "imag" => return Ok(V::float(*b)),
                _ => {}
            },
            Some(Obj::File(f)) => {
                if let Some(value) = files::stream_attr(f, n) {
                    return Ok(value);
                }
            }
            Some(Obj::Hash(h)) => {
                let (name, size, block) = h.borrow().params();
                match n {
                    "name" => return Ok(V::str(name)),
                    "digest_size" => return Ok(V::int(size)),
                    "block_size" => return Ok(V::int(block)),
                    "_rate_bits" if name.starts_with("sha3_") || name.starts_with("shake_") => {
                        return Ok(V::int(block * 8));
                    }
                    "_capacity_bits" if name.starts_with("sha3_") || name.starts_with("shake_") => {
                        return Ok(V::int(1600 - block * 8));
                    }
                    "_suffix" if name.starts_with("sha3_") => return Ok(V::bytes(vec![6])),
                    "_suffix" if name.starts_with("shake_") => return Ok(V::bytes(vec![31])),
                    _ => {}
                }
            }
            Some(Obj::Module { attrs, class, .. }) => {
                let cls = class.borrow().clone();
                let desc = if cls.is_none() {
                    None
                } else {
                    self.class_lookup(&cls, n)
                };
                if let Some(v) = &desc
                    && self.data_descriptor(v)
                {
                    return self.descriptor(v.clone(), x, &cls);
                }
                if let Some(v) = attrs.attr(n) {
                    if matches!(v.obj(), Some(Obj::Lazy(..))) {
                        let actual = self.resolve_lazy(&v)?;
                        attrs.put(n, actual.clone());
                        return Ok(actual);
                    }
                    return Ok(v);
                }
                if let Some(v) = desc {
                    return self.descriptor(v, x, &cls);
                }
                if let Some(v) = self.base_entry("module", n, Some(x)) {
                    return Ok(v);
                }
                if self.type_method("object", n) && n != "__new__" {
                    return Ok(V::builtin_method(n, x));
                }
                if n == "__annotate__" {
                    attrs.put(n, V::NONE);
                    return ok();
                }
                if n == "__doc__" {
                    return Ok(self.classes["module"]
                        .attrs()
                        .and_then(|a| a.attr(n))
                        .filter(|d| !d.is_none())
                        .unwrap_or_else(|| V::str("")));
                }
                let label = attrs
                    .attr("__name__")
                    .and_then(|v| v.text().map(|s| format!(" '{s}'")))
                    .unwrap_or_default();
                return Err(err(
                    "AttributeError",
                    format!("module{label} has no attribute '{n}'"),
                ));
            }
            _ => {}
        }
        if x.is_num() {
            match n {
                "real" if x.type_name() == "bool" => return Ok(V::int(x.small().unwrap())),
                "real" => return Ok(x.clone()),
                "imag" => return Ok(if x.is_int() { V::int(0) } else { V::float(0.0) }),
                "numerator" if x.is_int() => return Ok(V::big(x.integer().unwrap())),
                "denominator" if x.is_int() => return Ok(V::int(1)),
                _ => {}
            }
        }
        if let Some(v) = x.attrs().and_then(|a| a.attr(n)) {
            // A stored lazy thunk retains its identity. A constant evaluator
            // is a fresh callable on each read, wrapping the same value.
            if n.starts_with("evaluate_")
                && let Some(Obj::Record { kind, attrs }) = v.obj()
                && kind == "_ConstEvaluator"
                && matches!(x.obj(), Some(Obj::Record { kind, .. }) if matches!(kind.as_str(),
                    "TypeVar" | "TypeVarTuple" | "ParamSpec" | "TypeAliasType"))
            {
                return Ok(V::new(Obj::Record {
                    kind: kind.clone(),
                    attrs: attrs.clone(),
                }));
            }
            return Ok(v);
        }
        if n == "__doc__" {
            return ok();
        }
        if n.starts_with("__") && n.ends_with("__") && !x.is_user() && x.class_name().is_none() {
            let kind = x.type_name();
            let kind = if kind == "bool" { "int" } else { kind.as_ref() };
            if let Some(v) = self.base_entry(kind, n, Some(x)) {
                return Ok(v);
            }
        }
        if n == "__new__" && x.class_name().is_none() {
            return self.get_attr(&self.type_of(x)?, n);
        }
        if self.has_native_method(x, n) || self.type_method("object", n) && n != "__new__" {
            return Ok(V::builtin_method(n, x));
        }
        Err(attr_error(x, n))
    }
    pub fn set_attr(&mut self, x: &V, n: &str, v: &V) -> Py {
        if let Some(target) = x.proxy_value()? {
            return self.set_attr(&target, n, v);
        }
        if (x.is_user() || x.class_name().is_some() || x.fault().is_some())
            && let Some(m) = self.special(x, "__setattr__")?
        {
            return self.call(&m, &[V::str(n), v.clone()], &Kw::new());
        }
        self.default_set(x, n, v)
    }
    pub fn default_set(&mut self, x: &V, n: &str, v: &V) -> Py {
        if matches!(x.obj(),Some(Obj::Record{kind,..}) if kind=="traceback") {
            return self.link_traceback(x, n, v);
        }
        if matches!(x.storage().obj(), Some(Obj::Future(_))) && self.write_future_field(x, n, v)? {
            return ok();
        }
        if let Some(Obj::Record { kind, attrs }) = x.obj()
            && kind == "frame"
        {
            match n {
                "f_trace" => {}
                "f_trace_lines" | "f_trace_opcodes" => {
                    if v.type_name() != "bool" {
                        return Err(ty("attribute value type must be bool"));
                    }
                }
                "f_lineno" => {
                    return Err(value_error(
                        "jumping to another source line is not supported by native frames",
                    ));
                }
                _ => return Err(attr_error(x, n)),
            }
            attrs.put(n, v.clone());
            return ok();
        }
        if n == "__module__"
            && let Some(Obj::Record { kind, attrs }) = x.obj()
            && matches!(
                kind.as_str(),
                "TypeAliasType" | "TypeVar" | "TypeVarTuple" | "ParamSpec"
            )
        {
            attrs.put(n, v.clone());
            return ok();
        }
        if matches!(x.obj(),Some(Obj::Record{kind,..}) if kind=="TypeAliasType")
            && matches!(
                n,
                "__name__" | "__qualname__" | "__type_params__" | "__value__" | "__parameters__"
            )
        {
            return Err(err("AttributeError", "readonly attribute"));
        }
        if let Some(Obj::Generator(g)) = x.obj()
            && matches!(n, "__name__" | "__qualname__")
        {
            if v.text().is_none() {
                return Err(ty(format!("{n} must be set to a string object")));
            }
            g.names.borrow_mut()[usize::from(n == "__qualname__")] = v.clone();
            return ok();
        }
        if let Some(Obj::Property(fields)) = x.obj() {
            if matches!(n, "__doc__" | "__name__") {
                fields.put(n, v.clone());
                return ok();
            }
            if matches!(n, "fget" | "fset" | "fdel" | "__isabstractmethod__") {
                return Err(err("AttributeError", "readonly attribute"));
            }
        }
        if n == "__dict__"
            && let Some(fault) = x.fault()
        {
            if !matches!(v.storage().obj(), Some(Obj::Dict(_, false))) {
                return Err(ty("__dict__ must be set to a dictionary"));
            }
            fault.attrs.replace(v.clone());
            fault.dict_exposed.set(true);
            return ok();
        }
        if n == "cell_contents"
            && let Some(Obj::Cell(cell)) = x.obj()
        {
            cell.replace(v.clone());
            return ok();
        }
        if n == "__code__"
            && let Some(Obj::Function(f)) = x.obj()
        {
            return self.assign_code(f, v);
        }
        if let Some(Obj::Function(f)) = x.obj()
            && f.set_metadata(n, v)?
        {
            return ok();
        }
        if n == "__class__" && matches!(x.obj(), Some(Obj::Bound(..) | Obj::Function(_))) {
            return Err(ty(
                "__class__ assignment only supported for mutable types or ModuleType subclasses",
            ));
        }
        if let Some(Obj::Module { attrs, .. }) = x.obj() {
            if n == "__annotate__" && !v.is_none() {
                if !self
                    .builtin_call("callable", std::slice::from_ref(v), &Kw::new())?
                    .identical(&V::TRUE)
                {
                    return Err(ty("__annotate__ must be callable or None"));
                }
                attrs.remove("__annotations__");
            }
            if n == "__annotations__" {
                attrs.remove("__annotate__");
            }
        }
        if n == "__module__"
            && let Some(Obj::Record { kind, attrs }) = x.obj()
            && kind == "sentinel"
        {
            attrs.put(n, v.clone());
            return ok();
        }
        if x.readonly_metadata()
            || matches!(x.storage().obj(), Some(Obj::Partial(..)))
                && matches!(n, "args" | "keywords" | "func")
        {
            return Err(attr_error(x, n));
        }
        if matches!(x.obj(),Some(Obj::Class(c)) if c.immutable.get()) {
            return Err(ty(format!(
                "cannot set '{n}' attribute of immutable type '{}'",
                self.type_label(x)?
            )));
        }
        if let Some(Obj::Class(c)) = x.obj() {
            if n == "__name__" {
                if v.as_str()?.contains('\0') {
                    return Err(value_error("type name must not contain null characters"));
                }
                if pytext::special(v.as_str()?) {
                    codec::encode(v.as_str()?, "utf-8", "strict")?;
                }
                c.py_name.replace(v.clone());
                return ok();
            }
            if n == "__qualname__" {
                if v.text().is_none() {
                    return Err(ty("can only assign string to __qualname__"));
                }
                c.qualname.replace(v.clone());
                return ok();
            }
            if n == "__annotate__" {
                if !v.is_none()
                    && !self
                        .builtin_call("callable", std::slice::from_ref(v), &Kw::new())?
                        .identical(&V::TRUE)
                {
                    return Err(ty("__annotate__ must be callable or None"));
                }
                c.attrs.put("__annotate_func__", v.clone());
                if !v.is_none() {
                    c.attrs.remove("__annotations_cache__");
                }
                return ok();
            }
            if n == "__annotations__" {
                if c.attrs.attr(n).is_some() {
                    c.attrs.put(n, v.clone());
                    c.attrs.remove("__annotations_cache__");
                } else {
                    c.attrs.put("__annotations_cache__", v.clone());
                }
                c.attrs.remove("__annotate_func__");
                c.attrs.remove("__annotate__");
                return ok();
            }
        }
        if n == "__module__" && x.class_name().is_some() {
            x.attrs().unwrap().remove("__firstlineno__");
        }
        if n == "__dict__"
            && (x.class_name().is_some() || matches!(x.storage().obj(), Some(Obj::Module { .. })))
        {
            return Err(attr_error(x, n));
        }
        if n == "__bases__" && x.class_name().is_some() {
            return self.replace_bases(x, v);
        }
        if (x.is_user() || x.class_name().is_some() || x.fault().is_some())
            && let Some(d) = self.class_lookup(&self.type_of(x)?, n)
        {
            if matches!(d.obj(), Some(Obj::Member(..))) {
                return self.set_member(&d, x, Some(v));
            }
            if let Some(set) = self.special(&d, "__set__")? {
                self.call(&set, &[x.clone(), v.clone()], &Kw::new())?;
                return ok();
            }
        }
        if n == "__class__" {
            return self.replace_class(x, v);
        }
        if !x.allows_dict() {
            return Err(self.no_dict_error(x, n));
        }
        if n == "__dict__"
            && let Some(Obj::Instance {
                attrs,
                dict_exposed,
                ..
            }) = x.obj()
        {
            if !matches!(v.storage().obj(), Some(Obj::Dict(_, false))) {
                return Err(ty("__dict__ must be set to a dictionary"));
            }
            attrs.replace(v.clone());
            dict_exposed.set(true);
            return ok();
        }
        let a = x.attrs().ok_or_else(|| attr_error(x, n))?;
        self.store_attribute(&a, n, v)?;
        if x.class_name().is_some() {
            self.update_type_slot(x, n)?
        }
        ok()
    }
    pub fn del_attr(&mut self, x: &V, n: &str) -> Py {
        if matches!(x.storage().obj(), Some(Obj::Future(_)))
            && matches!(
                n,
                "_cancel_message"
                    | "_asyncio_future_blocking"
                    | "_log_traceback"
                    | "_log_destroy_pending"
            )
        {
            return Err(attr_error(x, n));
        }
        if matches!(x.obj(), Some(Obj::Generator(_))) && matches!(n, "__name__" | "__qualname__") {
            return Err(ty(format!("{n} cannot be deleted")));
        }
        if let Some(target) = x.proxy_value()? {
            return self.del_attr(&target, n);
        }
        if n == "__module__"
            && let Some(Obj::Record { kind, attrs }) = x.obj()
            && kind == "sentinel"
        {
            attrs.remove(n).ok_or_else(|| attr_error(x, n))?;
            return ok();
        }
        if x.readonly_metadata() {
            return Err(attr_error(x, n));
        }
        if let Some(Obj::Property(fields)) = x.obj()
            && matches!(n, "__name__" | "__doc__")
        {
            fields.remove(n);
            return ok();
        }
        if matches!(x.obj(),Some(Obj::Class(c)) if c.immutable.get()) {
            return Err(ty("cannot delete attributes of immutable type"));
        }
        if (x.is_user() || x.class_name().is_some() || x.fault().is_some())
            && let Some(m) = self.special(x, "__delattr__")?
        {
            return self.call1(&m, &V::str(n));
        }
        self.default_delete(x, n)
    }
    pub fn default_delete(&mut self, x: &V, n: &str) -> Py {
        if matches!(x.obj(),Some(Obj::Record{kind,..}) if kind=="traceback") {
            if n == "tb_next" {
                return Err(ty("can't delete tb_next attribute"));
            }
            return Err(attr_error(x, n));
        }
        if let Some(Obj::Module { attrs, .. }) = x.obj() {
            if n == "__annotate__" {
                return Err(ty("cannot delete __annotate__ attribute"));
            }
            if n == "__annotations__" && attrs.attr(n).is_some() {
                attrs.remove("__annotate__");
            }
        }
        if let Some(Obj::Record { kind, attrs }) = x.obj()
            && kind == "frame"
        {
            if n == "f_trace" {
                attrs.put(n, V::NONE);
                return ok();
            }
            if n == "f_trace_lines" {
                return Err(ty("can't delete numeric/char attribute"));
            }
            return Err(err("AttributeError", format!("'{n}' cannot be deleted")));
        }
        if let Some(Obj::Class(c)) = x.obj() {
            if n == "__annotate__" {
                return Err(ty("cannot delete __annotate__"));
            }
            if n == "__annotations__" && !c.builtin {
                let explicit = c.attrs.remove(n);
                let cache = c.attrs.remove("__annotations_cache__");
                if explicit.is_none() && cache.is_none() {
                    return Err(err("AttributeError", n));
                }
                c.attrs.remove("__annotate_func__");
                c.attrs.remove("__annotate__");
                return ok();
            }
        }
        if n == "__class__" {
            return Err(ty("can't delete __class__ attribute"));
        }
        if let Some(name) = x.class_name()
            && matches!(
                n,
                "__name__" | "__qualname__" | "__bases__" | "__type_params__" | "__doc__"
            )
        {
            return Err(ty(format!(
                "cannot delete '{n}' attribute of type '{name}'"
            )));
        }
        if n == "__dict__"
            && (x.fault().is_some() || matches!(x.storage().obj(), Some(Obj::Partial(_))))
        {
            return Err(ty("cannot delete __dict__"));
        }
        if n == "__dict__"
            && (x.class_name().is_some() || matches!(x.storage().obj(), Some(Obj::Module { .. })))
        {
            return Err(attr_error(x, n));
        }
        if n == "cell_contents"
            && let Some(Obj::Cell(cell)) = x.obj()
        {
            cell.replace(V::UNBOUND);
            return ok();
        }
        if n == "__code__" && matches!(x.obj(), Some(Obj::Function(_))) {
            return Err(ty("__code__ must be set to a code object"));
        }
        if let Some(Obj::Function(f)) = x.obj()
            && f.set_metadata(n, &V::NONE)?
        {
            return ok();
        }
        if x.readonly_metadata() {
            return Err(attr_error(x, n));
        }
        if matches!(x.obj(),Some(Obj::Class(c)) if c.builtin) {
            return Err(ty("cannot delete attributes of immutable built-in type"));
        }
        if (x.is_user() || x.class_name().is_some() || x.fault().is_some())
            && let Some(d) = self.class_lookup(&self.type_of(x)?, n)
        {
            if matches!(d.obj(), Some(Obj::Member(..))) {
                return self.set_member(&d, x, None);
            }
            if let Some(del) = self.special(&d, "__delete__")? {
                return self.call1(&del, x);
            }
        }
        if !x.allows_dict() {
            return Err(self.no_dict_error(x, n));
        }
        let attrs = x.attrs().ok_or_else(|| attr_error(x, n))?;
        if attrs.storage().map()?.custom.get() {
            self.remove_item(attrs.storage(), &V::str(n))?
                .ok_or_else(|| attr_error(x, n))?;
        } else {
            attrs.remove(n).ok_or_else(|| attr_error(x, n))?;
        }
        if x.class_name().is_some() {
            self.update_type_slot(x, n)?
        }
        ok()
    }
    pub fn match_class(&mut self, x: &V, cls: &V, names: &V, count: usize) -> Py {
        if cls.class_name().is_none() {
            return Err(ty("called match pattern must be a class type"));
        }
        if !self.isinstance(x, cls)? {
            return Ok(V::END);
        }
        let mut fields = vec![];
        let mut values = vec![];
        if count != 0 {
            if let Some(pos) = self.get_optional(cls, "__match_args__")? {
                let Some(Obj::Tuple(t)) = pos.obj() else {
                    return Err(ty("__match_args__ must be a tuple"));
                };
                if t.len() < count {
                    return Err(ty("too many positional sub-patterns"));
                }
                fields.extend_from_slice(&t[..count]);
            } else if count == 1
                && (cls.identical(&self.classes["bool"])
                    || matches!(
                        cls.base_kind().as_deref(),
                        Some(
                            "bytearray"
                                | "bytes"
                                | "dict"
                                | "float"
                                | "frozendict"
                                | "frozenset"
                                | "int"
                                | "list"
                                | "set"
                                | "str"
                                | "tuple"
                        )
                    ))
            {
                values.push(x.clone());
            } else {
                return Err(ty("class accepts no positional sub-patterns"));
            }
        }
        fields.extend(names.as_list()?.borrow().iter().cloned());
        let mut seen = HashSet::new();
        for n in &fields {
            if !seen.insert(n.as_str()?) {
                return Err(ty("multiple sub-patterns for attribute"));
            }
            let Some(v) = self.get_optional(x, n.as_str()?)? else {
                return Ok(V::END);
            };
            values.push(v);
        }
        Ok(V::tuple(values))
    }
}

impl Vm {
    fn update_type_slot(&mut self, owner: &V, name: &str) -> Py<()> {
        if name == "__del__" {
            self.refresh_finalizers(owner)
        }
        if self.mixed_classes.is_empty()
            || !matches!(
                name,
                "__abs__"
                    | "__add__"
                    | "__aiter__"
                    | "__and__"
                    | "__anext__"
                    | "__await__"
                    | "__bool__"
                    | "__buffer__"
                    | "__call__"
                    | "__contains__"
                    | "__del__"
                    | "__delattr__"
                    | "__delete__"
                    | "__delitem__"
                    | "__eq__"
                    | "__float__"
                    | "__floordiv__"
                    | "__ge__"
                    | "__get__"
                    | "__getattr__"
                    | "__getattribute__"
                    | "__getitem__"
                    | "__gt__"
                    | "__hash__"
                    | "__iadd__"
                    | "__iand__"
                    | "__ifloordiv__"
                    | "__ilshift__"
                    | "__imatmul__"
                    | "__imod__"
                    | "__imul__"
                    | "__index__"
                    | "__init__"
                    | "__int__"
                    | "__invert__"
                    | "__ior__"
                    | "__ipow__"
                    | "__irshift__"
                    | "__isub__"
                    | "__iter__"
                    | "__itruediv__"
                    | "__ixor__"
                    | "__le__"
                    | "__len__"
                    | "__lshift__"
                    | "__lt__"
                    | "__matmul__"
                    | "__mod__"
                    | "__mul__"
                    | "__ne__"
                    | "__neg__"
                    | "__new__"
                    | "__next__"
                    | "__or__"
                    | "__pos__"
                    | "__pow__"
                    | "__radd__"
                    | "__rand__"
                    | "__release_buffer__"
                    | "__repr__"
                    | "__rfloordiv__"
                    | "__rlshift__"
                    | "__rmatmul__"
                    | "__rmod__"
                    | "__rmul__"
                    | "__ror__"
                    | "__rpow__"
                    | "__rrshift__"
                    | "__rshift__"
                    | "__rsub__"
                    | "__rtruediv__"
                    | "__rxor__"
                    | "__set__"
                    | "__setattr__"
                    | "__setitem__"
                    | "__str__"
                    | "__sub__"
                    | "__truediv__"
                    | "__xor__"
            )
        {
            return Ok(());
        }
        // Ordinary slot lookups are dynamic, with no subclass cache to
        // refresh. A mixed-key namespace can run user equality during that
        // refresh. Its errors escape after the owner's mutation is committed.
        let key = V::str(name);
        for weak in self.mixed_classes.clone() {
            let Some(child) = weak.upgrade().map(V::from_rc) else {
                continue;
            };
            if child.identical(owner) || !self.subtype(&child, owner) {
                continue;
            }
            let Some(Obj::Class(class)) = child.obj() else {
                continue;
            };
            if class
                .mro
                .borrow()
                .iter()
                .take_while(|base| !base.identical(owner))
                .any(|base| base.attrs().and_then(|a| a.attr(name)).is_some())
            {
                continue;
            }
            self.lookup(&class.attrs, &key)?;
        }
        Ok(())
    }
    fn refresh_finalizers(&self, ancestor: &V) {
        for item in gc::classes() {
            if self.subtype(&item, ancestor)
                && let Some(Obj::Class(c)) = item.obj()
            {
                c.has_finalizer
                    .set(self.class_lookup(&item, "__del__").is_some());
            }
        }
    }
    fn replace_bases(&mut self, cls: &V, value: &V) -> Py {
        let Some(Obj::Class(class)) = cls.obj() else {
            return Err(ty("expected a class"));
        };
        let Some(Obj::Tuple(bases)) = value.storage().obj() else {
            return Err(ty("can only assign tuple to __bases__"));
        };
        if bases.is_empty() {
            return Err(ty("can only assign non-empty tuple to __bases__"));
        }
        for base in bases {
            if base.class_name().is_none() {
                return Err(ty("__bases__ must be a tuple of classes"));
            }
            if self.subtype(base, cls) {
                return Err(ty("a __bases__ item causes an inheritance cycle"));
            }
        }
        self.validate_layout(bases, class.slots)?;
        let old = Self::layout_base(&class.bases.borrow())
            .cloned()
            .unwrap_or_default();
        let new = Self::layout_base(bases).ok_or_else(|| ty("empty bases"))?;
        let root = |value: &V| match value.obj() {
            Some(Obj::Class(c)) if c.builtin => Some(value.id()),
            Some(Obj::Class(c)) => c
                .mro
                .borrow()
                .iter()
                .find(|v| matches!(v.obj(),Some(Obj::Class(c)) if c.builtin))
                .map(V::id),
            _ => None,
        };
        // Reparenting may inherit dictionary/weakref support which was
        // previously introduced on the child. It cannot add storage.
        if root(&old)!=root(new)||slots::slot_layout(&old)!=slots::slot_layout(new)
            ||bases.iter().any(|v|matches!(v.obj(),Some(Obj::Class(base)) if
                (base.has_dict&&!class.has_dict)||(base.weak_refs&&!class.weak_refs)||base.slots+class.slot_names.len()>class.slots)){
            return Err(ty("__bases__ assignment: object layout differs"))
        }
        // Compute all dependent orders from an immutable snapshot. A failed
        // C3 merge in a grandchild must leave every class unchanged.
        let mut affected = gc::classes()
            .into_iter()
            .filter(|v| self.subtype(v, cls))
            .collect::<Vec<_>>();
        affected.sort_by_key(|v| {
            if let Some(Obj::Class(c)) = v.obj() {
                c.mro.borrow().len()
            } else {
                0
            }
        });
        if affected.iter().any(|item|matches!(item.obj(),Some(Obj::Class(c)) if self.class_lookup(&c.meta.borrow(),"mro").is_some())){
            return self.relinearize(cls,bases,if value.is_user(){value.clone()}else{V::NONE},&affected)
        }
        let mut orders = HashMap::new();
        for item in &affected {
            let Some(Obj::Class(c)) = item.obj() else {
                unreachable!()
            };
            let order = if item.identical(cls) {
                linearize(bases, &orders)?
            } else {
                linearize(&c.bases.borrow(), &orders)?
            };
            orders.insert(item.id(), order);
        }
        class.base_tuple.replace(if value.is_user() {
            value.clone()
        } else {
            V::NONE
        });
        class.bases.replace(bases.to_vec());
        for item in affected {
            if let Some(Obj::Class(c)) = item.obj() {
                c.mro.replace(orders.remove(&item.id()).unwrap());
                c.mro_index.set(0);
                c.cache_order(&item);
                c.mro_epoch.update(|n| n + 1);
                c.has_finalizer
                    .set(self.class_lookup(&item, "__del__").is_some());
            }
        }
        ok()
    }
}
