use super::*;
mod policy;
impl Vm {
    pub(crate) fn run_main(&mut self) -> Py {
        let Some(target) = self.program.entry_module.clone() else {
            return self.import("__main__");
        };
        let entry = self
            .program
            .modules
            .iter()
            .find(|m| m.name == target && !m.package)
            .ok_or_else(|| err("ImportError", "missing linked entry module"))?
            .entry;
        let attrs = V::dict();
        let module = V::new(Obj::Module {
            name: "__main__".into(),
            attrs: attrs.clone(),
            class: RefCell::default(),
        });
        attrs.put("__name__", V::str("__main__"));
        attrs.put("__builtins__", self.builtins.clone());
        for key in ["__spec__", "__loader__", "__package__", "__doc__"] {
            attrs.put(key, V::NONE);
        }
        // Package initializers can import __main__. Only the actual entry
        // sees the resolved module name and filename in its spec and argv.
        self.modules.put("__main__", module.clone());
        let sys = self.import("sys")?;
        if target != "__main__" {
            let argv = self.get_attr(&sys, "argv")?;
            self.set_item(&argv, &V::int(0), &V::str("-m"))?;
        }
        let parent = target.rsplit_once('.').map_or("", |p| p.0);
        if !parent.is_empty() {
            self.import(parent)?;
        }
        let spec = self.module_spec(&target);
        let origin = self.get_attr(&spec, "origin")?;
        let loader = self.get_attr(&spec, "loader")?;
        // Directory and ZIP applications keep argv[0] as the executable.
        if target != "__main__" {
            let argv = self.get_attr(&sys, "argv")?;
            self.set_item(&argv, &V::int(0), &origin)?;
        }
        attrs.put("__file__", origin);
        attrs.put("__loader__", loader);
        attrs.put("__package__", V::str(parent));
        attrs.put("__spec__", spec);
        attrs.put("__cached__", V::NONE);
        if let Some(doc) = &self.program.functions[entry as usize].doc {
            attrs.put("__doc__", V::str(doc));
        }
        self.run_module_body(entry, &attrs)?;
        Ok(module)
    }

    pub fn module_spec(&self, name: &str) -> V {
        let name = if name == "__main__" {
            self.program.entry_module.as_deref().unwrap_or(name)
        } else {
            name
        };
        let code = self.program.modules.iter().find(|m| m.name == name);
        if code.is_none() && !abi::MODULES.contains(&name) {
            return V::NONE;
        }
        let package = code.is_some_and(|m| m.package);
        let parent = if package {
            name
        } else {
            name.rsplit_once('.').map_or("", |p| p.0)
        };
        // Modules imported before importlib.machinery bootstraps still need
        // a spec. Once the class exists, use its descriptors and equality.
        let instance = self
            .classes
            .get("ModuleSpec")
            .and_then(|cls| self.allocate_instance(cls).ok());
        let spec = instance.as_ref().and_then(V::attrs).unwrap_or_else(V::dict);
        spec.put("name", V::str(name));
        if instance.is_none() {
            spec.put("parent", V::str(parent));
        }
        let info = V::dict();
        info.put("name", V::str(name));
        for op in ["get_code", "get_source", "is_package", "create_module"] {
            info.put(op, V::native(format!("importlib._loader_{op}")));
        }
        if code.is_some() {
            info.put(
                "get_resource_reader",
                V::native("importlib._loader_get_resource_reader"),
            );
        }
        if code.is_some_and(|m| !m.namespace) {
            info.put("get_data", V::native("importlib._loader_get_data"));
            info.put("get_filename", V::native("importlib._loader_get_filename"));
            info.put(
                "exec_module",
                V::bound(V::native("importlib._loader_exec_module"), V::str(name)),
            );
        }
        let loader = V::new(Obj::Record {
            kind: "_NativeLoader".into(),
            attrs: info.clone(),
        });
        spec.put("loader", loader);
        spec.put("loader_state", V::NONE);
        spec.put("cached", V::NONE);
        spec.put("has_location", V::bool(code.is_some_and(|m| !m.namespace)));
        spec.put(
            "origin",
            match code {
                None => V::str("built-in"),
                Some(m) if m.namespace => V::NONE,
                Some(m) => V::str(
                    self.base
                        .join(&self.program.functions[m.entry as usize].file)
                        .to_string_lossy(),
                ),
            },
        );
        let search = if package {
            V::list(vec![V::str(
                self.base.join(name.replace('.', "/")).to_string_lossy(),
            )])
        } else {
            V::NONE
        };
        spec.put("submodule_search_locations", search);
        if code.is_some_and(|m| !m.namespace) {
            info.put("path", spec.attr("origin").unwrap_or_default());
        }
        instance.unwrap_or_else(|| {
            V::new(Obj::Record {
                kind: "ModuleSpec".into(),
                attrs: spec,
            })
        })
    }
    pub fn import(&mut self, name: &str) -> Py {
        if name.is_empty() {
            return Err(value_error("Empty module name"));
        }
        if let Some(m) = self.modules.attr(name) {
            return if m.is_none() {
                Err(err(
                    "ModuleNotFoundError",
                    format!("import of {name} halted; None in sys.modules"),
                ))
            } else {
                Ok(m)
            };
        }
        let parent = if let Some((base, child)) = name.rsplit_once('.') {
            let p = self.import(base)?;
            if let Some(v) = self.modules.attr(name) {
                return Ok(v);
            }
            Some((p, child))
        } else {
            None
        };
        let code = self
            .program
            .modules
            .iter()
            .find(|m| m.name == name)
            .map(|m| (m.entry, m.package, m.namespace));
        if code.is_none() && !abi::MODULES.contains(&name) {
            if let Some(result) = self.find_custom_module(name, parent.as_ref().map(|(p, _)| p))? {
                if let Some((p, child)) = parent
                    && let Some(ns) = p.attrs()
                {
                    ns.put(child, result.clone());
                }
                self.finish_lazy(name, &result)?;
                return Ok(result);
            }
            let e = err("ModuleNotFoundError", format!("No module named '{name}'"));
            e.fault().unwrap().members().put("name", V::str(name));
            return Err(e);
        }
        let attrs = if name == "builtins" {
            self.builtins.clone()
        } else {
            V::dict()
        };
        let module = V::new(Obj::Module {
            name: name.into(),
            attrs: attrs.clone(),
            class: RefCell::default(),
        });
        attrs.put("__name__", V::str(name));
        let package = if code.is_some_and(|(_, package, _)| package) {
            name
        } else {
            name.rsplit_once('.').map_or("", |p| p.0)
        };
        attrs.put(
            "__package__",
            if name == "__main__" {
                V::NONE
            } else {
                V::str(package)
            },
        );
        attrs.put("__doc__", V::NONE);
        let spec = self.module_spec(name);
        attrs.put(
            "__loader__",
            spec.attrs()
                .and_then(|ns| ns.attr("loader"))
                .unwrap_or_default(),
        );
        if code.is_some_and(|(_, package, _)| package)
            && let Some(search) = spec
                .attrs()
                .and_then(|ns| ns.attr("submodule_search_locations"))
        {
            attrs.put("__path__", search);
        }
        attrs.put(
            "__spec__",
            if name == "__main__" {
                V::NONE
            } else {
                spec.clone()
            },
        );
        if let Some(fields) = spec.attrs() {
            fields.put("_initializing", V::TRUE);
        }
        self.modules.put(name, module.clone());
        let result = if let Some((id, _, namespace)) = code {
            let meta = &self.program.functions[id as usize];
            attrs.put(
                "__file__",
                if namespace {
                    V::NONE
                } else {
                    V::str(self.base.join(&meta.file).to_string_lossy())
                },
            );
            attrs.put("__builtins__", self.builtins.clone());
            if let Some(doc) = &meta.doc {
                attrs.put("__doc__", V::str(doc));
            }
            self.run_module_body(id, &attrs)
        } else {
            self.init_module(name, &attrs)
        };
        if let Some(fields) = spec.attrs() {
            fields.put("_initializing", V::FALSE);
        }
        if let Err(e) = result {
            // Remove only this failed initialization. Completed imports are cached.
            self.modules.remove(name);
            return Err(e);
        }
        if name == "importlib.machinery"
            && let Some(spec) = attrs.attr("ModuleSpec")
            && matches!(spec.obj(), Some(Obj::Class(_)))
        {
            self.classes.insert("ModuleSpec".into(), spec);
        }
        let result = self
            .modules
            .attr(name)
            .ok_or_else(|| self.key_error(&V::str(name)))?;
        if let Some((p, child)) = parent
            && let Some(ns) = p.attrs()
        {
            ns.put(child, result.clone());
        }
        self.finish_lazy(name, &result)?;
        Ok(result)
    }
    fn run_module_body(&mut self, id: u32, attrs: &V) -> Py {
        let env = V::new(Obj::Env(Env {
            cells: V::NONE,
            parent: V::NONE,
            builtins: self.builtins.clone(),
            globals: attrs.clone(),
            vars: attrs.clone(),
            code: id,
        }));
        let mut activation = self.activation(id, env, V::NONE);
        self.invoke(&mut activation)
    }
    // runpy can assign a different __name__ to a module. Accept only an
    // initializer already linked into this executable, never function code,
    // source text, bytecode, or an index supplied by the caller.
    pub fn run_linked_code(&mut self, code: &V, attrs: &V) -> Py {
        let Some(Obj::Code { index, .. }) = code.obj() else {
            return Err(ty("expected a linked module code object"));
        };
        if !self
            .program
            .modules
            .iter()
            .any(|m| m.entry == *index && !m.namespace)
        {
            return Err(err(
                "ImportError",
                "code is not a linked module initializer",
            ));
        }
        if !matches!(attrs.obj(), Some(Obj::Dict(_, false))) {
            return Err(ty("expected a globals dictionary"));
        }
        if attrs.attr("__builtins__").is_none() {
            attrs.put("__builtins__", self.builtins.clone())
        }
        if let Some(doc) = &self.program.functions[*index as usize].doc {
            attrs.put("__doc__", V::str(doc))
        }
        self.run_module_body(*index, attrs)?;
        ok()
    }
    // Re-run a linked module initializer in a caller-supplied namespace. No
    // loader can hand the runtime a source file or Python bytecode to run.
    pub fn exec_linked_module(&mut self, name: &str, module: &V) -> Py {
        let code = self
            .program
            .modules
            .iter()
            .find(|m| m.name == name && !m.namespace)
            .ok_or_else(|| err("ImportError", "module initializer is not linked"))?;
        let attrs = module.attrs().ok_or_else(|| ty("expected a module"))?;
        let id = code.entry;
        let label = attrs.attr("__name__").unwrap_or_default();
        if label.text() != Some(name) {
            return Err(err(
                "ImportError",
                format!("loader for {name} cannot handle this module"),
            ));
        }
        attrs.put("__builtins__", self.builtins.clone());
        if let Some(doc) = &self.program.functions[id as usize].doc {
            attrs.put("__doc__", V::str(doc));
        }
        self.run_module_body(id, &attrs)?;
        ok()
    }

    fn find_custom_module(&mut self, name: &str, parent: Option<&V>) -> Py<Option<V>> {
        let Some(path) = self
            .modules
            .attr("sys")
            .and_then(|s| s.attrs())
            .and_then(|ns| ns.attr("meta_path"))
        else {
            return Ok(None);
        };
        let fullname = V::str(name);
        let search = parent
            .and_then(V::attrs)
            .and_then(|ns| ns.attr("__path__"))
            .unwrap_or_default();
        for finder in self.collect_iter(&path)? {
            let Some(find) = self.get_optional(&finder, "find_spec")? else {
                continue;
            };
            let spec = self.call(
                &find,
                &[fullname.clone(), search.clone(), V::NONE],
                &Kw::new(),
            )?;
            if spec.is_none() {
                continue;
            }
            let loader = self.get_attr(&spec, "loader")?;
            let locations = self
                .get_optional(&spec, "submodule_search_locations")?
                .unwrap_or_default();
            if loader.is_none() && locations.is_none() {
                return Err(err("ImportError", "missing loader"));
            }
            let mut module = if let Some(create) = self.get_optional(&loader, "create_module")? {
                self.call1(&create, &spec)?
            } else if !loader.is_none() {
                return Err(err(
                    "ImportError",
                    "loaders that define exec_module() must also define create_module()",
                ));
            } else {
                V::NONE
            };
            if module.is_none() {
                module = self.construct("module", std::slice::from_ref(&fullname), &Kw::new())?
            }
            let attrs = module
                .attrs()
                .ok_or_else(|| ty("module must have a namespace"))?;
            if attrs.attr("__name__").is_none_or(|v| v.is_none()) {
                attrs.put("__name__", fullname.clone())
            }
            if attrs.attr("__loader__").is_none_or(|v| v.is_none()) {
                attrs.put("__loader__", loader.clone())
            }
            if attrs.attr("__package__").is_none_or(|v| v.is_none()) {
                attrs.put("__package__", self.get_attr(&spec, "parent")?)
            }
            if !locations.is_none() && attrs.attr("__path__").is_none() {
                attrs.put("__path__", locations)
            }
            if attrs.attr("__file__").is_none()
                && let Some(flag) = self.get_optional(&spec, "has_location")?
                && self.truth(&flag)?
            {
                attrs.put("__file__", self.get_attr(&spec, "origin")?);
                if let Some(cached) = self.get_optional(&spec, "cached")?
                    && !cached.is_none()
                {
                    attrs.put("__cached__", cached);
                }
            }
            attrs.put("__spec__", spec.clone());
            self.set_attr(&spec, "_initializing", &V::TRUE)?;
            self.modules.put(name, module.clone());
            let result = if loader.is_none() {
                ok()
            } else {
                self.get_attr(&loader, "exec_module")
                    .and_then(|execute| self.call1(&execute, &module))
            };
            let finished = self.set_attr(&spec, "_initializing", &V::FALSE);
            let result = result.and(finished);
            if let Err(e) = result {
                self.modules.remove(name);
                return Err(e);
            }
            let loaded = self
                .modules
                .attr(name)
                .ok_or_else(|| self.key_error(&fullname))?;
            return Ok(Some(loaded));
        }
        Ok(None)
    }

    pub fn import_attr(&mut self, module: &V, name: &str) -> Py {
        if let Some(Obj::Lazy(base, _)) = module.obj() {
            if let Some(value) = self
                .modules
                .attr(base)
                .and_then(|m| m.attrs())
                .and_then(|ns| ns.attr(name))
            {
                return Ok(value);
            }
            return Ok(V::new(Obj::Lazy(base.clone(), Some(name.to_owned()))));
        }
        if let Some(x) = self.get_optional(module, name)? {
            return Ok(x);
        }
        if let Some(Obj::Module { name: base, .. }) = module.obj() {
            let target = format!("{base}.{name}");
            if self.program.modules.iter().any(|m| m.name == target)
                || abi::MODULES.contains(&target.as_str())
            {
                return self.import(&target);
            }
            if module.attrs().and_then(|ns| ns.attr("__path__")).is_some() {
                match self.import(&target) {
                    Ok(child) => return Ok(child),
                    Err(e)
                        if e.is_err("ModuleNotFoundError")
                            && e.fault()
                                .and_then(|f| f.member("name"))
                                .is_some_and(|n| n.text() == Some(&target)) => {}
                    Err(e) => return Err(e),
                }
            }
            return Err(err(
                "ImportError",
                format!("cannot import name '{name}' from '{base}'"),
            ));
        }
        Err(err("ImportError", format!("cannot import name '{name}'")))
    }
    pub fn import_all(&mut self, module: &V, vars: &V) -> Py {
        let attrs = module.attrs().ok_or_else(|| ty("module expected"))?;
        let explicit = attrs.attr("__all__");
        let names = self.collect_iter(explicit.as_ref().unwrap_or(&attrs))?;
        for name in &names {
            let n = name.as_str()?;
            if explicit.is_some() || !n.starts_with('_') {
                vars.put(n, self.import_attr(module, n)?);
            }
        }
        ok()
    }
    pub fn resolve_lazy(&mut self, lazy: &V) -> Py {
        let Some(Obj::Lazy(module, attr)) = lazy.obj() else {
            return Ok(lazy.clone());
        };
        let m = self.import(module)?;
        match attr.as_deref() {
            None => Ok(m),
            Some("") => self.import(module.split('.').next().unwrap()),
            Some(n) => {
                let result = self.import_attr(&m, n)?;
                self.remove_item(&self.lazy_modules.clone(), &V::str(format!("{module}.{n}")))?;
                Ok(result)
            }
        }
    }
}

fn relative_target(package: &str, level: usize, tail: &str) -> Py<String> {
    if package.is_empty() {
        return Err(err(
            "ImportError",
            "attempted relative import with no known parent package",
        ));
    }
    let mut parts = package.split('.').collect::<Vec<_>>();
    if level > parts.len() {
        return Err(err(
            "ImportError",
            "attempted relative import beyond top-level package",
        ));
    }
    parts.truncate(parts.len() + 1 - level);
    if !tail.is_empty() {
        parts.push(tail)
    }
    Ok(parts.join("."))
}

impl Vm {
    pub fn import_module(&mut self, args: &[V], kw: &Kw) -> Py {
        arity("import_module", args, 0, 2)?;
        keywords("import_module", kw, &["name", "package"])?;
        if !args.is_empty() && kw.contains_key("name")
            || args.len() == 2 && kw.contains_key("package")
        {
            return Err(ty("duplicate import_module argument"));
        }
        let name = args
            .first()
            .or_else(|| kw.get("name"))
            .ok_or_else(|| ty("missing module name"))?
            .as_str()?;
        if !name.starts_with('.') {
            return self.import(name);
        }
        let package = args
            .get(1)
            .or_else(|| kw.get("package"))
            .and_then(V::text)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ty("the package argument is required to perform a relative import"))?;
        let tail = name.trim_start_matches('.');
        self.import(&relative_target(package, name.len() - tail.len(), tail)?)
    }
    fn import_target(&mut self, name: &str, level: i64, scope: Option<&V>) -> Py<(String, String)> {
        if level < 0 {
            return Err(value_error("level must be >= 0"));
        }
        let (target, head) = if level != 0 {
            let globals = scope
                .filter(|g| g.is_dict())
                .ok_or_else(|| self.key_error(&V::str("'__name__' not in globals")))?;
            if globals.attr("__package__").is_none_or(|v| v.is_none())
                && globals.attr("__spec__").is_none_or(|v| v.is_none())
            {
                self.warn("ImportWarning","can't resolve package from __spec__ or __package__, falling back on __name__ and __path__",1)?;
            }
            let pkg = globals
                .attr("__package__")
                .filter(|v| !v.is_none())
                .or_else(|| {
                    globals
                        .attr("__spec__")
                        .and_then(|s| s.attrs()?.attr("parent"))
                })
                .or_else(|| {
                    globals.attr("__name__").and_then(|v| {
                        let text = v.text()?;
                        Some(if globals.attr("__path__").is_some() {
                            v
                        } else {
                            V::str(text.rsplit_once('.').map_or("", |p| p.0))
                        })
                    })
                })
                .ok_or_else(|| self.key_error(&V::str("'__name__' not in globals")))?;
            (
                relative_target(pkg.as_str()?, level as usize, name)?,
                relative_target(
                    pkg.as_str()?,
                    level as usize,
                    name.split('.').next().unwrap_or(""),
                )?,
            )
        } else {
            (
                name.to_owned(),
                name.split('.').next().unwrap_or("").to_owned(),
            )
        };
        Ok((target, head))
    }
    pub fn dunder_import(&mut self, args: &[V], kw: &Kw, lazy: bool) -> Py {
        const NAMES: [&str; 5] = ["name", "globals", "locals", "fromlist", "level"];
        arity("__import__", args, 0, 5)?;
        keywords("__import__", kw, &NAMES)?;
        if NAMES[..args.len()].iter().any(|n| kw.contains_key(*n)) {
            return Err(ty("duplicate import argument"));
        }
        let arg = |i: usize| args.get(i).or_else(|| kw.get(NAMES[i]));
        let name = arg(0).ok_or_else(|| ty("missing module name"))?.as_str()?;
        let level = arg(4).map(V::as_i64).transpose()?.unwrap_or(0);
        let (target, head) = self.import_target(name, level, arg(1))?;
        if lazy && let Some(pending) = self.register_lazy(&target, arg(1), arg(3))? {
            return Ok(pending);
        }
        let result = self.import(&target)?;
        if let Some(from) = arg(3)
            && self.truth(from)?
        {
            if result.attrs().and_then(|a| a.attr("__path__")).is_some() {
                for member in self.collect_iter(from)? {
                    let child = member.as_str()?;
                    if child == "*" || self.has_attr(&result, child)? {
                        continue;
                    }
                    let qualified = format!("{target}.{child}");
                    if self.program.modules.iter().any(|m| m.name == qualified)
                        || abi::MODULES.contains(&qualified.as_str())
                    {
                        self.import(&qualified)?;
                    }
                }
            }
            return Ok(result);
        }
        if head == target {
            Ok(result)
        } else {
            self.import(&head)
        }
    }
}
