//! The registry contains only weak handles in both directions. Clearing a
//! referent may enqueue a call, but never calls user code from Drop.
use super::*;

thread_local! {
    static WATCHERS:RefCell<HashMap<u64,Vec<Weak<Obj>>>>=RefCell::new(HashMap::new());
    static WATCHING:Cell<bool>=const{Cell::new(false)};
}

pub struct Reference {
    id: u64,
    pub proxy: Option<bool>,
    target: RefCell<Weak<Obj>>,
    pub callback: RefCell<V>,
    pub hash: Cell<Option<i64>>,
}
// A frame may need to locate its unstarted owner without keeping the
// generator alive or adding a user-visible entry to getweakrefs().
pub fn frame_owner(obj: &V) -> V {
    V::new(Obj::WeakRef(Reference {
        id: 0,
        proxy: None,
        target: RefCell::new(obj.downgrade()),
        callback: RefCell::default(),
        hash: Cell::new(None),
    }))
}
impl Reference {
    pub fn kind(&self) -> &'static str {
        match self.proxy {
            None => "ReferenceType",
            Some(true) => "CallableProxyType",
            Some(false) => "ProxyType",
        }
    }
    pub fn upgrade(&self) -> Option<V> {
        self.target.borrow().upgrade().map(V::from_rc)
    }
}
impl Drop for Reference {
    fn drop(&mut self) {
        if self.id == 0 || self.target.get_mut().strong_count() == 0 {
            return;
        }
        let _ = WATCHERS.try_with(|w| {
            let Ok(mut table) = w.try_borrow_mut() else {
                return;
            };
            if let Some(observers) = table.get_mut(&self.id) {
                observers.retain(|r| r.strong_count() != 0);
                if observers.is_empty() {
                    table.remove(&self.id);
                }
            }
            WATCHING.set(!table.is_empty());
        });
    }
}
pub fn watching() -> bool {
    WATCHING.get()
}
pub fn reset() {
    WATCHERS.with_borrow_mut(HashMap::clear);
    WATCHING.set(false);
}
pub fn refs(obj: &V) -> Vec<V> {
    WATCHERS.with_borrow(|table| {
        table
            .get(&obj.id())
            .into_iter()
            .flatten()
            .filter_map(Weak::upgrade)
            .map(V::from_rc)
            .collect()
    })
}

pub fn expire(id: u64, dead: Option<&HashSet<u64>>) {
    let Some(observers) = WATCHERS.with_borrow_mut(|table| {
        let group = table.remove(&id);
        WATCHING.set(!table.is_empty());
        group
    }) else {
        return;
    };
    let mut deferred = Vec::new();
    for observer in observers.into_iter().rev() {
        let Some(reference) = observer.upgrade().map(V::from_rc) else {
            continue;
        };
        let Some(Obj::WeakRef(link)) = reference.storage().obj() else {
            continue;
        };
        // Callback-free references remain usable by finalizers, and stay
        // live if the target resurrects. They are cleared in the second pass.
        if dead.is_some() && link.callback.borrow().is_none() {
            deferred.push(observer);
            continue;
        }
        link.target.take();
        let cb = link.callback.take();
        if !cb.is_none() && !dead.is_some_and(|set| set.contains(&reference.id())) {
            super::finalization::notify(reference, cb);
        }
    }
    if !deferred.is_empty() {
        deferred.reverse();
        WATCHERS.with_borrow_mut(|w| w.entry(id).or_default().extend(deferred));
        WATCHING.set(true);
    }
}
pub fn clear_after_finalizers(id: u64) {
    let observers = WATCHERS.with_borrow_mut(|w| {
        let group = w.remove(&id);
        WATCHING.set(!w.is_empty());
        group
    });
    for reference in observers
        .into_iter()
        .flatten()
        .filter_map(|v| v.upgrade())
        .map(V::from_rc)
    {
        if let Some(Obj::WeakRef(link)) = reference.storage().obj() {
            link.target.take();
            link.callback.take();
        }
    }
}
pub fn supported(x: &V) -> bool {
    match x.obj() {
        Some(Obj::Iter(it)) if it.kind == "_tee" => true,
        Some(Obj::Record { kind, .. })
            if matches!(
                kind.as_str(),
                "TypeVar"
                    | "TypeVarTuple"
                    | "ParamSpec"
                    | "ParamSpecArgs"
                    | "ParamSpecKwargs"
                    | "GenericAlias"
                    | "UnionType"
            ) =>
        {
            true
        }
        Some(Obj::Exception(e)) => matches!(e.class.obj(),Some(Obj::Class(c)) if c.weak_refs),
        Some(Obj::Instance { class, .. }) => {
            matches!(class.borrow().obj(),Some(Obj::Class(c)) if c.weak_refs)
        }
        Some(
            Obj::Function(_)
            | Obj::Code { .. }
            | Obj::Class(_)
            | Obj::Generator(_)
            | Obj::Bound(..)
            | Obj::Partial(..)
            | Obj::Future(_)
            | Obj::Queue(_)
            | Obj::Set(..)
            | Obj::Memory(_)
            | Obj::File(_)
            | Obj::Native(_)
            | Obj::Module { .. }
            | Obj::Pattern(..),
        ) => true,
        _ => false,
    }
}
impl V {
    /// The strong handle lasts for the entire forwarded operation, even
    /// if a descriptor or a callback releases the last external reference.
    pub fn proxy_value(&self) -> Py<Option<V>> {
        if let Some(Obj::WeakRef(r)) = self.obj()
            && r.proxy.is_some()
        {
            return r.upgrade().map(Some).ok_or_else(|| {
                err(
                    "ReferenceError",
                    "weakly-referenced object no longer exists",
                )
            });
        }
        Ok(None)
    }
}
impl Vm {
    pub fn make_weakref(&mut self, args: &[V], kw: &Kw, is_proxy: bool) -> Py {
        self.reference_for_class(args, kw, is_proxy, None)
    }
    pub fn reference_for_class(
        &mut self,
        args: &[V],
        kw: &Kw,
        is_proxy: bool,
        cls: Option<&V>,
    ) -> Py {
        no_kw("ref", kw)?;
        arity("ref", args, 1, 2)?;
        let obj = &args[0];
        if !supported(obj) {
            return Err(ty(format!(
                "cannot create weak reference to '{}' object",
                obj.type_name()
            )));
        }
        let proxy = if is_proxy {
            Some(self.is_callable(obj)?)
        } else {
            None
        };
        let callback = args.get(1).cloned().unwrap_or_default();
        if cls.is_none()&&callback.is_none()&&let Some(existing)=refs(obj).into_iter().find(|v|
            matches!(v.obj(),Some(Obj::WeakRef(r)) if r.proxy==proxy&&r.callback.borrow().is_none())){
            return Ok(existing)
        }
        let bare = cls.is_none() && callback.is_none();
        let reference = V::new(Obj::WeakRef(Reference {
            id: obj.id(),
            proxy,
            target: RefCell::new(obj.downgrade()),
            callback: RefCell::new(callback),
            hash: Cell::new(None),
        }));
        let reference = if let Some(cls) = cls {
            self.allocate_with_payload(cls, reference)?
        } else {
            reference
        };
        WATCHERS.with_borrow_mut(|table|{
            let group=table.entry(obj.id()).or_default();
            if bare{let first_ref=proxy.is_some()&&group.first().and_then(Weak::upgrade).is_some_and(|o|matches!(&*o,Obj::WeakRef(r) if r.proxy.is_none()&&r.callback.borrow().is_none()));group.insert(usize::from(first_ref),reference.downgrade());}else{group.push(reference.downgrade());}
        });
        WATCHING.set(true);
        Ok(reference)
    }
}
