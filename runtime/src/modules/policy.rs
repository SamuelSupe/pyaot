//! Module-level import policy, hooks and pending-name accounting. Imports
//! still resolve exclusively against the sealed native module graph.
use super::*;

impl Vm {
    pub fn import_statement(
        &mut self,
        fr: &Frame,
        flags: u32,
        name: &V,
        from: &V,
        level: &V,
    ) -> Py {
        use abi::imports::*;
        let mut lazy = flags & LAZY != 0;
        if flags & ELIGIBLE != 0 && !lazy {
            lazy = self.lazy_all;
            if !lazy && let Some(names) = fr.globals().attr("__lazy_modules__") {
                let (target, _) =
                    self.import_target(name.as_str()?, level.as_i64()?, Some(fr.globals()))?;
                lazy = self.contains(&names, &V::str(target))?;
            }
        }
        let hook = if lazy {
            "__lazy_import__"
        } else {
            "__import__"
        };
        let callable = self.frame_builtin(fr, hook).map_err(|e| {
            if e.is_err("NameError") {
                err("ImportError", format!("{hook} not found"))
            } else {
                e
            }
        })?;
        let args = [
            name.clone(),
            fr.globals().clone(),
            fr.vars().clone(),
            from.clone(),
            level.clone(),
        ];
        let mut module = if matches!(callable.obj(),Some(Obj::Native(n)) if n==hook) {
            self.dunder_import(&args, &Kw::new(), lazy)?
        } else {
            self.call(&callable, &args, &Kw::new())?
        };
        if from.is_none() && name.as_str()?.contains('.') {
            if let Some(Obj::Lazy(full, _)) = module.obj() {
                if flags & ALIASED == 0 {
                    return Ok(V::new(Obj::Lazy(full.clone(), Some(String::new()))));
                }
            } else if flags & ALIASED != 0 {
                for part in name.as_str()?.split('.').skip(1) {
                    module = self.import_attr(&module, part)?;
                }
            }
        }
        Ok(module)
    }
    pub(super) fn register_lazy(
        &mut self,
        name: &str,
        scope: Option<&V>,
        from: Option<&V>,
    ) -> Py<Option<V>> {
        let mut from = from.cloned().unwrap_or_default();
        if from.text().is_some() {
            from = V::tuple(vec![from])
        }
        if !self.lazy_filter.is_none() {
            let caller = scope.and_then(|ns| ns.attr("__name__")).unwrap_or_default();
            let enabled = self.call(
                &self.lazy_filter.clone(),
                &[caller, V::str(name), from.clone()],
                &Kw::new(),
            )?;
            if !self.truth(&enabled)? {
                return Ok(None);
            }
        }
        let loaded = self.modules.attr(name);
        let members = if from.is_none() {
            vec![]
        } else {
            self.collect_iter(&from)?
        };
        for item in &members {
            item.as_str()?;
        }
        let pending = self.lazy_modules.clone();
        if loaded.is_none() {
            self.put_item(&pending, &V::str(name), &V::NONE)?;
        }
        for member in &members {
            let child = member.as_str()?;
            if loaded
                .as_ref()
                .and_then(|m| m.attrs())
                .and_then(|a| a.attr(child))
                .is_none()
            {
                self.put_item(&pending, &V::str(format!("{name}.{child}")), &V::NONE)?;
            }
        }
        Ok(Some(V::new(Obj::Lazy(name.into(), None))))
    }
    pub(super) fn finish_lazy(&mut self, name: &str, module: &V) -> Py<()> {
        let pending = self.lazy_modules.clone();
        if pending.map()?.len() == 0 {
            return Ok(());
        }
        self.remove_item(&pending, &V::str(name))?;
        if let Some(ns) = module.attrs() {
            let prefix = format!("{name}.");
            for (key, _) in pending.map()?.snapshot() {
                if let Some(member) = key.text().and_then(|text| text.strip_prefix(&prefix))
                    && ns.attr(member).is_some()
                {
                    self.remove_item(&pending, &key)?;
                }
            }
        }
        Ok(())
    }
}
