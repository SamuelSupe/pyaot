use super::*;

impl Class {
    // A single tuple per order preserves __mro__ identity. It owns the
    // defining class just as the public tuple does in a cyclic Python heap.
    pub(super) fn cache_order(&self, cls: &V) {
        self.mro_tuple.replace(V::tuple(self.full_order(cls)));
    }
    pub fn full_order(&self, cls: &V) -> Vec<V> {
        let mut order = self.mro.borrow().clone();
        let i = self.mro_index.get();
        if i <= order.len() {
            order.insert(i, cls.clone());
        }
        order
    }
}

impl Vm {
    pub fn default_mro(&self, cls: &V) -> Py {
        let Some(Obj::Class(c)) = cls.obj() else {
            return Err(ty("mro() requires a type"));
        };
        let mut result = c3(&c.bases.borrow())?;
        result.insert(0, cls.clone());
        Ok(V::list(result))
    }

    pub(super) fn metaclass_mro(&mut self, cls: &V) -> Py<()> {
        let Some(Obj::Class(c)) = cls.obj() else {
            return Err(ty("expected a type"));
        };
        let meta = c.meta.borrow().clone();
        let Some(hook) = self.class_lookup(&meta, "mro") else {
            return Ok(());
        };
        let before = c.mro_epoch.get();
        let bound = self.descriptor(hook, cls, &meta)?;
        let value = self.call0(&bound)?;
        let mut order = self.collect_iter(&value)?;
        // A hook may have committed a nested __bases__ update.
        if before != c.mro_epoch.get() {
            return Ok(());
        }
        if order.is_empty() {
            return Err(ty("type MRO must not be empty"));
        }
        let kind = cls.base_kind();
        for base in &order {
            let Some(Obj::Class(other)) = base.obj() else {
                return Err(ty(format!(
                    "mro() returned a non-class ('{}')",
                    base.type_name()
                )));
            };
            if base.identical(cls) {
                continue;
            }
            if other.slots > c.slots || base.base_kind().is_some_and(|k| Some(k) != kind) {
                return Err(ty(format!(
                    "mro() returned base with unsuitable layout ('{}')",
                    other.name
                )));
            }
        }
        let Some(index) = order.iter().position(|v| v.identical(cls)) else {
            return Err(ty(format!(
                "super(type, obj): obj (type {0}) is not an instance or subtype of type ({0}).",
                c.name
            )));
        };
        order.remove(index);
        c.mro_index.set(index);
        c.mro.replace(order);
        c.has_finalizer
            .set(self.class_lookup(cls, "__del__").is_some());
        Ok(())
    }

    pub(super) fn relinearize(&mut self, cls: &V, bases: &[V], tuple: V, affected: &[V]) -> Py {
        let Some(Obj::Class(class)) = cls.obj() else {
            return Err(ty("expected a class"));
        };
        let original_epoch = class.mro_epoch.get();
        let old_tuple = class.base_tuple.replace(tuple);
        let old_bases = class.bases.replace(bases.to_vec());
        let mut changed = Vec::new();
        // type.mro(cls) in a user hook must see the tentative bases and all
        // earlier parent updates. Restore those orders if any descendant fails.
        let result = (|| {
            for item in affected {
                let Some(Obj::Class(c)) = item.obj() else {
                    unreachable!()
                };
                let order = c3(&c.bases.borrow())?;
                changed.push((
                    c,
                    c.mro.replace(order),
                    c.mro_index.replace(0),
                    c.has_finalizer.get(),
                    c.mro_epoch.get(),
                    c.mro_tuple.borrow().clone(),
                ));
                self.metaclass_mro(item)?;
                c.cache_order(item);
                c.has_finalizer
                    .set(self.class_lookup(item, "__del__").is_some());
            }
            ok()
        })();
        if result.is_err() {
            if original_epoch == class.mro_epoch.get() {
                class.base_tuple.replace(old_tuple);
                class.bases.replace(old_bases);
            }
            for (c, order, index, finalizer, epoch, cached) in changed {
                if epoch != c.mro_epoch.get() {
                    continue;
                }
                c.mro.replace(order);
                c.mro_index.set(index);
                c.mro_tuple.replace(cached);
                c.has_finalizer.set(finalizer);
            }
        } else {
            for (c, _, _, _, _, _) in changed {
                c.mro_epoch.update(|n| n + 1);
            }
        }
        result
    }
}
