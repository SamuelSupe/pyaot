//! PEP 667: optimized frames expose a write-through mapping, while the
//! locals() builtin returns an independent snapshot. A proxy owns the
//! lexical environment, so it remains usable after the frame has returned.
use super::*;
impl V {
    pub fn locals_proxy(&self) -> V {
        V::new(Obj::FrameLocals(self.clone()))
    }
}
impl Vm {
    // A first write to an unbound local must use its canonical name, even
    // when the key is only equal to a string and not itself a str.
    fn proxy_key(&mut self, env: &V, key: &V) -> Py<V> {
        if !key.is_user() {
            return Ok(key.clone());
        }
        let hash = self.hash_value(key)?;
        let info = &self.program.functions[env.as_env().code as usize];
        let names = info
            .locals
            .iter()
            .chain(&info.freevars)
            .chain(&info.cellvars)
            .cloned()
            .collect::<Vec<_>>();
        for name in names {
            let text = V::str(name);
            if self.hash_value(&text)? == hash && self.equal(&text, key)? {
                return Ok(text);
            }
        }
        Ok(key.clone())
    }
    fn local_slot(&self, env: &V, key: &V) -> Option<V> {
        let name = key.text()?;
        let e = env.as_env();
        let code = &self.program.functions[e.code as usize];
        if code
            .cellvars
            .iter()
            .chain(&code.freevars)
            .any(|n| n == name)
        {
            e.cell(name)
        } else {
            None
        }
    }
    pub fn proxy_lookup(&mut self, env: &V, key: &V) -> Py<Option<V>> {
        let key = &self.proxy_key(env, key)?;
        if let Some(cell) = self.local_slot(env, key) {
            return Ok(cell.cell_value());
        }
        self.lookup(&env.as_env().vars, key)
    }
    pub fn proxy_assign(&mut self, env: &V, key: &V, value: &V) -> Py {
        let key = &self.proxy_key(env, key)?;
        if let Some(cell) = self.local_slot(env, key)
            && let Some(Obj::Cell(slot)) = cell.obj()
        {
            slot.replace(value.clone());
            return ok();
        }
        self.put_item(&env.as_env().vars, key, value)
    }
    pub fn proxy_remove(&mut self, env: &V, key: &V) -> Py {
        let key = &self.proxy_key(env, key)?;
        let scope = env.as_env();
        let info = &self.program.functions[scope.code as usize];
        if let Some(name) = key.text()
            && info
                .locals
                .iter()
                .chain(&info.freevars)
                .chain(&info.cellvars)
                .any(|n| n == name)
        {
            return Err(value_error(
                "cannot remove local variables from FrameLocalsProxy",
            ));
        }
        self.remove_item(&scope.vars, key)?
            .ok_or_else(|| self.key_error(key))
    }
    pub fn proxy_methods(&mut self, obj: &V, env: &V, name: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(name, kw)?;
        match name {
            "__len__" => {
                arity(name, args, 0, 0)?;
                Ok(V::int(self.length(obj)? as i64))
            }
            "__contains__" => {
                arity(name, args, 1, 1)?;
                self.contains(obj, &args[0]).map(V::bool)
            }
            "__getitem__" => {
                arity(name, args, 1, 1)?;
                self.get_item(obj, &args[0])
            }
            "__setitem__" => {
                arity(name, args, 2, 2)?;
                self.set_item(obj, &args[0], &args[1])
            }
            "__delitem__" => {
                arity(name, args, 1, 1)?;
                self.del_item(obj, &args[0])
            }
            "__iter__" | "__reversed__" | "copy" | "keys" | "items" | "values" => {
                arity(name, args, 0, 0)?;
                let d = self.locals_snapshot(env.as_env())?;
                if name == "copy" {
                    return Ok(d);
                }
                if name == "__iter__" {
                    return self.iter(&d);
                }
                if name == "__reversed__" {
                    let mut keys = self.collect_iter(&d)?;
                    keys.reverse();
                    return Ok(V::list(keys));
                }
                let view = self.call_method(&d, name, &[])?;
                Ok(V::list(self.collect_iter(&view)?))
            }
            "update" | "__ior__" => {
                arity(name, args, 1, 1)?;
                let data = match args[0].storage().obj() {
                    Some(Obj::FrameLocals(e)) => self.locals_snapshot(e.as_env())?,
                    Some(Obj::Dict(_, false)) => args[0].clone(),
                    _ if name == "__ior__" => return Ok(V::NOT_IMPL),
                    _ => {
                        return Err(ty(
                            "update() argument must be dict or another FrameLocalsProxy",
                        ));
                    }
                };
                for (k, v) in data.map()?.snapshot() {
                    self.proxy_assign(env, &k, &v)?;
                }
                if name == "__ior__" {
                    Ok(obj.clone())
                } else {
                    ok()
                }
            }
            "pop" | "get" | "setdefault" => {
                arity(name, args, 1, 2)?;
                let key = &args[0];
                if let Some(v) = self.proxy_lookup(env, key)? {
                    if name == "pop" {
                        self.proxy_remove(env, key)?;
                    }
                    return Ok(v);
                }
                if name == "pop" && args.len() == 1 {
                    return Err(self.key_error(key));
                }
                let value = args.get(1).cloned().unwrap_or_default();
                if name == "setdefault" {
                    self.proxy_assign(env, key, &value)?;
                }
                Ok(value)
            }
            _ => Err(attr_error(obj, name)),
        }
    }
}
