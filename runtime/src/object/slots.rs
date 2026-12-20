//! Slot values live outside the public instance dictionary. A descriptor has
//! an owner and a fixed offset, so a subclass may reuse a private field name.
use super::*;

pub(super) struct Layout {
    pub slots: Vec<String>,
    pub offset: usize,
    pub dict: bool,
    pub weak: bool,
}
impl Vm {
    pub(super) fn class_layout(&mut self, name: &str, bases: &[V], attrs: &V) -> Py<Layout> {
        let mut layout = Layout {
            slots: Vec::new(),
            offset: 0,
            dict: false,
            weak: false,
        };
        let mut solid: Option<V> = None;
        for base in bases {
            let Some(Obj::Class(c)) = base.obj() else {
                return Err(ty("bases must be types"));
            };
            layout.dict |= c.has_dict;
            layout.weak |= c.weak_refs;
            if c.slots != 0 {
                let mut ancestor = base.clone();
                while let Some(Obj::Class(k)) = ancestor.obj() {
                    let parent = k
                        .bases
                        .borrow()
                        .iter()
                        .find(|v| matches!(v.obj(),Some(Obj::Class(p)) if p.slots==c.slots))
                        .cloned();
                    if let Some(p) = parent {
                        ancestor = p
                    } else {
                        break;
                    }
                }
                if let Some(prev) = &solid
                    && !self.subtype(prev, &ancestor)
                    && !self.subtype(&ancestor, prev)
                {
                    return Err(ty("multiple bases have instance lay-out conflict"));
                }
                if c.slots > layout.offset {
                    solid = Some(ancestor);
                    layout.offset = c.slots
                }
            }
        }
        let Some(slots) = attrs.attr("__slots__") else {
            layout.dict = true;
            layout.weak = true;
            return Ok(layout);
        };
        let items = if slots.text().is_some() {
            vec![slots]
        } else {
            self.collect_iter(&slots)?
        };
        for s in items {
            let key = s.as_str()?;
            if !key
                .chars()
                .next()
                .is_some_and(|c| c == '_' || c.is_alphabetic())
                || !key.chars().all(|c| c == '_' || c.is_alphanumeric())
            {
                return Err(ty("__slots__ must be identifiers"));
            }
            match key {
                "__dict__" => {
                    if layout.dict {
                        return Err(ty("__dict__ slot disallowed: we already got one"));
                    }
                    layout.dict = true;
                }
                "__weakref__" => {
                    if layout.weak {
                        return Err(ty("__weakref__ slot disallowed: we already got one"));
                    }
                    layout.weak = true;
                }
                _ => {
                    let key = abi::mangle(name, key).into_owned();
                    if attrs.attr(&key).is_some() {
                        return Err(value_error(format!(
                            "'{key}' in __slots__ conflicts with class variable"
                        )));
                    }
                    layout.slots.push(key);
                }
            }
        }
        layout.slots.sort();
        Ok(layout)
    }
    pub fn allocate_instance(&self, cls: &V) -> Py {
        if cls.base_kind().is_some() {
            return Err(ty("object.__new__ is not safe for this type"));
        }
        self.allocate_with_payload(cls, V::NONE)
    }
    pub(crate) fn allocate_with_payload(&self, cls: &V, payload: V) -> Py {
        let Some(Obj::Class(c)) = cls.obj() else {
            return Err(ty("object.__new__ requires a type"));
        };
        if self.subtype(cls, &self.classes["type"]) {
            return Err(ty("object.__new__ cannot create a type"));
        }
        if let Some(names) = c.attrs.attr("__abstractmethods__")
            && names.is_set()
            && names.map()?.len() != 0
        {
            let mut missing = names
                .map()?
                .snapshot()
                .into_iter()
                .filter_map(|(n, _)| n.text().map(str::to_owned))
                .collect::<Vec<_>>();
            missing.sort();
            let plural = if missing.len() == 1 { "" } else { "s" };
            return Err(ty(format!(
                "Can't instantiate abstract class {} without an implementation for abstract method{plural} '{}'",
                c.name,
                missing.join("', '")
            )));
        }
        let slots = if c.slots == 0 {
            V::NONE
        } else {
            V::list(vec![V::END; c.slots])
        };
        Ok(V::new(Obj::Instance {
            class: RefCell::new(cls.clone()),
            attrs: RefCell::new(V::dict()),
            slots,
            payload,
            dict_exposed: Cell::new(false),
            finalized: Cell::new(false),
        }))
    }
    fn member_slot<'a>(&self, descriptor: &V, obj: &'a V) -> Py<(&'a RefCell<Vec<V>>, usize)> {
        let Some(Obj::Member(owner, name, index)) = descriptor.obj() else {
            return Err(ty("expected a member descriptor"));
        };
        let (class, slots) = match obj.obj() {
            Some(Obj::Instance { class, slots, .. }) => (class.borrow().clone(), slots),
            Some(Obj::Exception(e)) => (e.class.clone(), &e.slots),
            _ => return Err(ty("invalid receiver for slot")),
        };
        if !self.subtype(&class, owner) {
            return Err(ty(format!(
                "descriptor '{name}' doesn't apply to '{}'",
                obj.type_name()
            )));
        }
        Ok((slots.as_list()?, *index))
    }
    pub fn get_member(&mut self, d: &V, obj: &V) -> Py {
        if let Some(Obj::Member(owner, name, usize::MAX)) = d.obj() {
            if !self.subtype(&self.type_of(obj)?, owner) {
                return Err(ty(format!(
                    "descriptor '{name}' doesn't apply to '{}'",
                    obj.type_name()
                )));
            }
            if name == "__class__" {
                return self.type_of(obj);
            }
            if self.subtype(owner, &self.classes["BaseException"])
                && name != "__dict__"
                && name != "__weakref__"
            {
                return self.get_exception_member(obj, name);
            }
            if let Some(Obj::File(f)) = obj.storage().obj()
                && let Some(value) = files::stream_attr(f, name)
            {
                return Ok(value);
            }
            if owner.identical(&self.classes["_TextIOBase"]) {
                return ok();
            }
            if name == "__dict__" {
                if obj.class_name().is_some() {
                    return Ok(V::new(Obj::Proxy(self.reflected_attrs(obj))));
                }
                if obj.allows_dict()
                    && !obj.readonly_metadata()
                    && let Some(attrs) = obj.expose_attrs()
                {
                    return Ok(attrs);
                }
                return Err(attr_error(obj, name));
            }
            if owner.identical(&self.classes["type"]) {
                return self.default_get(obj, name);
            }
            if let Some(Obj::Property(fields)) = obj.storage().obj() {
                return self.property_attribute(obj, fields, name);
            }
            if name == "__weakref__" {
                if !gc::weak::supported(obj) {
                    return Err(attr_error(obj, name));
                }
                return Ok(gc::weak::refs(obj).into_iter().next().unwrap_or_default());
            }
            if matches!(name.as_str(), "real" | "imag" | "numerator" | "denominator") {
                return self.get_attr(obj.storage(), name);
            }
            if let Some(Obj::Function(f)) = obj.obj() {
                return self
                    .function_attribute(f, name)?
                    .ok_or_else(|| attr_error(obj, name));
            }
            if matches!(
                owner.class_name(),
                Some(
                    "generator"
                        | "cell"
                        | "partial"
                        | "super"
                        | "method"
                        | "builtin_function_or_method"
                        | "member_descriptor"
                        | "getset_descriptor"
                        | "method_descriptor"
                        | "ParamSpec"
                        | "TypeVar"
                        | "TypeVarTuple"
                        | "TypeAliasType"
                        | "coroutine"
                        | "async_generator"
                        | "memoryview"
                        | "range"
                        | "slice"
                        | "frame"
                        | "traceback"
                )
            ) {
                return self.default_get(obj.storage(), name);
            }
            return obj
                .attrs()
                .and_then(|a| a.attr(name))
                .ok_or_else(|| attr_error(obj, name));
        }
        let (slots, i) = self.member_slot(d, obj)?;
        let value = slots.borrow().get(i).cloned().unwrap_or(V::END);
        if value.identical(&V::END) {
            let Some(Obj::Member(owner, name, _)) = d.obj() else {
                unreachable!()
            };
            let label = self.type_label(owner)?;
            let missing = err(
                "AttributeError",
                format!("'{label}' object has no attribute '{name}'"),
            );
            let attrs = missing.fault().unwrap().members();
            attrs.put("name", V::str(name));
            attrs.put("obj", obj.clone());
            return Err(missing);
        }
        Ok(value)
    }
    pub(super) fn no_dict_error(&self, x: &V, name: &str) -> V {
        let Ok(cls) = self.type_of(x) else {
            return attr_error(x, name);
        };
        let kind = x.type_name();
        if self.class_lookup(&cls, name).is_some() {
            return err(
                "AttributeError",
                format!("'{kind}' object attribute '{name}' is read-only"),
            );
        }
        if self.class_lookup(&cls, "__setattr__").is_some()
            || self.class_lookup(&cls, "__delattr__").is_some()
        {
            return attr_error(x, name);
        }
        crate::fault::attr_error_message(
            x,
            name,
            format!(
                "'{kind}' object has no attribute '{name}' and no __dict__ for setting new attributes"
            ),
        )
    }
    pub fn set_member(&mut self, d: &V, obj: &V, value: Option<&V>) -> Py {
        if let Some(Obj::Member(owner, name, usize::MAX)) = d.obj() {
            if !self.subtype(&self.type_of(obj)?, owner) {
                return Err(ty(format!(
                    "descriptor '{name}' doesn't apply to '{}'",
                    obj.type_name()
                )));
            }
            if self.subtype(owner, &self.classes["BaseException"])
                && name != "__dict__"
                && name != "__weakref__"
            {
                return self.write_exception_member(obj, name, value);
            }
            if name == "cell_contents"
                && let Some(Obj::Cell(cell)) = obj.obj()
            {
                cell.replace(value.cloned().unwrap_or(V::UNBOUND));
                return ok();
            }
            if name == "__dict__" {
                if !obj.allows_dict() || matches!(obj.storage().obj(), Some(Obj::Module { .. })) {
                    return Err(attr_error(obj, name));
                }
                let Some(Obj::Instance {
                    attrs,
                    dict_exposed,
                    ..
                }) = obj.obj()
                else {
                    return Err(attr_error(obj, name));
                };
                if let Some(dict) = value {
                    if !matches!(dict.storage().obj(), Some(Obj::Dict(_, false))) {
                        return Err(ty("__dict__ must be set to a dictionary"));
                    }
                    attrs.replace(dict.clone());
                    dict_exposed.set(true);
                } else {
                    attrs.replace(V::dict());
                    dict_exposed.set(false);
                }
                return ok();
            }
            if owner.identical(&self.classes["type"]) {
                if matches!(
                    name.as_str(),
                    "__mro__" | "__base__" | "__flags__" | "__itemsize__" | "__basicsize__"
                ) {
                    return Err(err("AttributeError", "readonly attribute"));
                }
                return if let Some(v) = value {
                    self.default_set(obj, name, v)
                } else {
                    self.default_delete(obj, name)
                };
            }
            if owner.identical(&self.classes["property"])
                && let Some(Obj::Property(fields)) = obj.storage().obj()
            {
                if name != "__name__" {
                    return Err(err("AttributeError", "readonly attribute"));
                }
                if let Some(v) = value {
                    fields.put(name, v.clone())
                } else {
                    fields.remove(name);
                }
                return ok();
            }
            if matches!(owner.class_name(), Some("frame" | "traceback"))
                && matches!(
                    name.as_str(),
                    "tb_next" | "f_trace" | "f_trace_lines" | "f_trace_opcodes" | "f_lineno"
                )
            {
                return if let Some(v) = value {
                    self.default_set(obj, name, v)
                } else {
                    self.default_delete(obj, name)
                };
            }
            if matches!(name.as_str(), "__name__" | "__qualname__")
                && let Some(Obj::Generator(g)) = obj.obj()
                && owner.identical(&self.type_of(obj)?)
            {
                let value = value
                    .filter(|v| v.text().is_some())
                    .ok_or_else(|| ty(format!("{name} must be set to a string object")))?;
                g.names.borrow_mut()[usize::from(name == "__qualname__")] = value.clone();
                return ok();
            }
            return Err(attr_error(obj, name));
        }
        let (slots, i) = self.member_slot(d, obj)?;
        let mut values = slots.borrow_mut();
        let target = values.get_mut(i).ok_or_else(|| ty("invalid slot offset"))?;
        if value.is_none() && target.identical(&V::END) {
            let Some(Obj::Member(_, name, _)) = d.obj() else {
                unreachable!()
            };
            return Err(err("AttributeError", name));
        }
        *target = value.cloned().unwrap_or(V::END);
        ok()
    }
}

// Slots are ordered by their mangled names at class creation. Compare the
// saved declarations, since descriptor bindings in __dict__ may have changed.
pub(super) fn slot_layout(cls: &V) -> Vec<Vec<String>> {
    let Some(Obj::Class(info)) = cls.obj() else {
        return vec![];
    };
    let bases = info.mro.borrow();
    std::iter::once(cls)
        .chain(bases.iter())
        .filter_map(|base| {
            let Obj::Class(c) = base.obj()? else {
                return None;
            };
            (!c.slot_names.is_empty()).then(|| c.slot_names.clone())
        })
        .collect()
}

impl Vm {
    pub(super) fn compatible_layout(&self, a: &V, b: &V) -> bool {
        if a.identical(b) {
            return true;
        }
        let (Some(Obj::Class(old)), Some(Obj::Class(new))) = (a.obj(), b.obj()) else {
            return false;
        };
        if old.builtin
            || new.builtin
            || old.has_dict != new.has_dict
            || old.weak_refs != new.weak_refs
            || old.slots != new.slots
        {
            return false;
        }
        let builtin = |c: &Class| {
            c.mro
                .borrow()
                .iter()
                .find(|v| matches!(v.obj(),Some(Obj::Class(k)) if k.builtin))
                .map(V::id)
        };
        // Matching final slot declarations are interchangeable only on top
        // of the same storage-bearing ancestor.
        let parent = |c: &Class| {
            c.mro
                .borrow()
                .iter()
                .find(|v| matches!(v.obj(),Some(Obj::Class(k)) if !k.slot_names.is_empty()))
                .map(V::id)
        };
        builtin(old) == builtin(new)
            && parent(old) == parent(new)
            && slot_layout(a) == slot_layout(b)
    }
    pub(super) fn replace_class(&self, x: &V, next: &V) -> Py {
        let Some(Obj::Class(new)) = next.obj() else {
            return Err(ty("__class__ must be set to a class"));
        };
        // ModuleType permits switching between the base and heap subclasses
        // when neither introduces storage beyond the namespace.
        if matches!(x.storage().obj(), Some(Obj::Module { .. }))
            && self.subtype(next, &self.classes["module"])
        {
            let previous = self.type_of(x)?;
            if matches!(previous.obj(),Some(Obj::Class(c)) if c.slots==0) && new.slots == 0 {
                match x.obj() {
                    Some(Obj::Module { class, .. }) => {
                        class.replace(if new.builtin { V::NONE } else { next.clone() });
                    }
                    Some(Obj::Instance { class, .. }) => {
                        class.replace(next.clone());
                    }
                    _ => unreachable!(),
                }
                return ok();
            }
        }
        let class = match x.obj() {
            Some(Obj::Instance { class, .. }) => class,
            Some(Obj::Class(cls)) if !cls.builtin => &cls.meta,
            _ => {
                return Err(ty(
                    "__class__ assignment only supported for mutable types or ModuleType subclasses",
                ));
            }
        };
        if new.builtin {
            return Err(ty(
                "__class__ assignment only supported for mutable types or ModuleType subclasses",
            ));
        }
        let previous = class.borrow().clone();
        if !self.compatible_layout(&previous, next) {
            return Err(ty(format!(
                "__class__ assignment: '{}' object layout differs from '{}'",
                new.name,
                x.type_name()
            )));
        }
        class.replace(next.clone());
        Ok(V::NONE)
    }
}
