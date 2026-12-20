//! Collector edges include private implementation storage. A Python heap
//! snapshot must not hand out live and mutable slot arrays or symbol tables.
use super::*;

thread_local! {
    static ARGUMENTS:RefCell<Vec<[u64;2]>>=const{RefCell::new(Vec::new())};
}

pub fn with_arguments<T>(args: &V, keywords: &V, call: impl FnOnce() -> T) -> T {
    struct Scope;
    impl Drop for Scope {
        fn drop(&mut self) {
            ARGUMENTS.with_borrow_mut(|stack| {
                stack.pop();
            });
        }
    }
    ARGUMENTS.with_borrow_mut(|stack| stack.push([args.id(), keywords.id()]));
    let _guard = Scope;
    call()
}

fn private_storage(node: &Obj, hidden: &mut HashSet<u64>) {
    match node {
        Obj::Env(env) => {
            hidden.insert(env.cells.id());
        }
        Obj::Instance {
            slots,
            payload,
            attrs,
            dict_exposed,
            ..
        } => {
            if !slots.is_none() {
                hidden.insert(slots.id());
            }
            if !payload.is_none() && !payload.is_user() {
                hidden.insert(payload.id());
            }
            if !dict_exposed.get() {
                hidden.insert(attrs.borrow().id());
            }
        }
        Obj::Exception(e) => {
            if !e.members.borrow().is_none() {
                hidden.insert(e.members.borrow().id());
            }
            if !e.dict_exposed.get() {
                hidden.insert(e.fields().id());
            }
            if !e.slots.is_none() {
                hidden.insert(e.slots.id());
            }
        }
        Obj::Class(c) => {
            hidden.insert(c.attrs.id());
        }
        Obj::Function(f) => {
            hidden.insert(f.metadata.id());
        }
        Obj::Property(fields) | Obj::Record { attrs: fields, .. } => {
            hidden.insert(fields.id());
        }
        _ => {}
    }
}

pub(super) fn collected(items: &[Rc<Obj>], dead: &[bool]) -> usize {
    let mut private = HashSet::new();
    for (o, &unused) in items.iter().zip(dead) {
        if unused {
            private_storage(o, &mut private)
        }
    }
    items
        .iter()
        .zip(dead)
        .filter(|(node, d)| **d && !private.contains(&(Rc::as_ptr(node) as u64)))
        .count()
}

fn visible(value: &V) -> bool {
    !value.is_unbound()
        && !value.identical(&V::END)
        && !matches!(
            value.obj(),
            Some(
                Obj::Env(_)
                    | Obj::Yielded(_)
                    | Obj::Deferred(_)
                    | Obj::BufferExport { .. }
                    | Obj::Lazy(..)
                    | Obj::Tls(_)
            )
        )
}

pub(super) fn snapshot_objects(age: Option<u8>) -> Vec<V> {
    let mut private = HashSet::new();
    let mut values = TRACKED.with_borrow(|tracked| {
        let mut found = Vec::new();
        for slot in tracked {
            let Some(rc) = slot.weak.upgrade() else {
                continue;
            };
            let value = V::from_rc(rc);
            if let Some(node) = value.obj() {
                private_storage(node, &mut private)
            }
            if slot.generation != generations::PERMANENT
                && age.is_none_or(|g| slot.generation == g)
                && visible(&value)
            {
                found.push(value)
            }
        }
        found
    });
    ARGUMENTS.with_borrow(|stack| private.extend(stack.iter().flatten().copied()));
    values.retain(|v| !private.contains(&v.id()));
    values
}

// Running generators keep their frame on the VM stack. Suspended ones
// own an activation. Expose local values as edges from the generator in
// both states, never as an extra reference from its private namespace.
fn generator_locals(vm: &Vm, value: &V) -> Option<V> {
    let Obj::Generator(g) = value.obj()? else {
        return None;
    };
    if let Some(activation) = g.state.try_borrow().ok()?.as_ref() {
        return Some(activation.frame.env.as_env().vars.clone());
    }
    vm.stack
        .iter()
        .rev()
        .find(|entry| entry.owner.identical(value))
        .map(|entry| entry.env.as_env().vars.clone())
}

fn edges(vm: &Vm, obj: &V, next: &mut dyn FnMut(&V)) {
    let mut add = |v: &V| {
        if visible(v) {
            next(v)
        }
    };
    match obj.obj() {
        Some(node @ Obj::Generator(_)) => {
            node.visit(&mut add);
            if let Some(locals) = generator_locals(vm, obj)
                && let Ok(map) = locals.map()
            {
                for (_, v) in map.snapshot() {
                    add(&v)
                }
            }
        }
        Some(Obj::Instance {
            class,
            attrs,
            slots,
            payload,
            dict_exposed,
            ..
        }) => {
            add(&class.borrow());
            if obj.allows_dict() {
                let fields = attrs.borrow();
                if dict_exposed.get() {
                    add(&fields)
                } else if let Ok(map) = fields.map() {
                    for (_, v) in map.snapshot() {
                        add(&v)
                    }
                }
            }
            if let Some(Obj::List(vals)) = slots.obj() {
                vals.borrow().iter().for_each(&mut add)
            }
            if !payload.is_none() {
                edges(vm, payload, &mut add)
            }
        }
        Some(Obj::Exception(e)) => {
            if e.dict_exposed.get() || e.fields().map().is_ok_and(|m| m.len() > 0) {
                add(&e.fields());
            }
            if !e.members.borrow().is_none() {
                for (_, value) in e.members().map().unwrap().snapshot() {
                    add(&value);
                }
            }
            add(&e.args.borrow());
            add(&e.class);
            add(&e.traceback.borrow());
            add(&e.cause.borrow());
            add(&e.context.borrow());
            if let Some(Obj::List(vals)) = e.slots.obj() {
                vals.borrow().iter().for_each(add)
            }
        }
        Some(Obj::Class(c)) => {
            c.bases.borrow().iter().for_each(&mut add);
            add(&c.mro_tuple.borrow());
            for (_, v) in c.attrs.map().unwrap().snapshot() {
                add(&v)
            }
        }
        Some(Obj::Function(f)) => {
            add(&f.attrs.borrow());
            for (_, v) in f.metadata.map().unwrap().snapshot() {
                add(&v)
            }
        }
        Some(Obj::Property(fields) | Obj::Record { attrs: fields, .. }) => {
            if let Ok(m) = fields.map() {
                for (_, v) in m.snapshot() {
                    add(&v)
                }
            }
        }
        Some(Obj::List(items)) => items.borrow().iter().rev().for_each(add),
        Some(Obj::Tuple(items)) => items.iter().rev().for_each(add),
        Some(Obj::Set(m, _)) => {
            for (k, _) in m.snapshot() {
                add(&k)
            }
        }
        Some(Obj::Dict(m, _)) => {
            let pairs = m.snapshot();
            let strings = pairs
                .iter()
                .all(|(k, _)| matches!(k.obj(), Some(Obj::Str(_))));
            for (k, v) in pairs {
                if !strings {
                    add(&k)
                }
                add(&v)
            }
        }
        Some(other) => other.visit(add),
        None => {}
    }
}

pub fn objects(age: Option<u8>) -> V {
    V::list(snapshot_objects(age))
}

pub fn referents(vm: &Vm, args: &[V]) -> V {
    let mut items = vec![];
    for obj in args {
        edges(vm, obj, &mut |v| items.push(v.clone()))
    }
    V::list(items)
}

pub fn referrers(vm: &Vm, args: &[V]) -> V {
    let mut items = snapshot_objects(None);
    // Fast local slots are part of the running frame, not a visible dictionary.
    let active = vm
        .stack
        .iter()
        .filter(|frame| {
            matches!(
                vm.program.functions[frame.code as usize].scope,
                abi::Scope::Function | abi::Scope::Comprehension
            )
        })
        .map(|frame| frame.env.as_env().vars.id());
    let hidden: HashSet<u64> = items
        .iter()
        .filter_map(|obj| generator_locals(vm, obj).map(|v| v.id()))
        .chain(active)
        .collect();
    items.retain(|obj| {
        let mut found = false;
        if hidden.contains(&obj.id()) {
            return false;
        }
        edges(vm, obj, &mut |v| {
            found |= args.iter().any(|needle| needle.identical(v))
        });
        found
    });
    V::list(items)
}
