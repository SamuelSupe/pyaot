//! Cells are real Python objects and may themselves contain cell objects.
//! Keep their table separate from plain locals so an ordinary CellType value
//! supplied as an argument is never accidentally dereferenced.
use super::*;

pub(crate) const CAPTURE: u32 = u32::MAX - 1;
const TYPES: u32 = u32::MAX;

impl V {
    pub fn cell(value: V) -> V {
        Self::new(Obj::Cell(RefCell::new(value)))
    }
    pub fn cell_value(&self) -> Option<V> {
        let Some(Obj::Cell(r)) = self.obj() else {
            return None;
        };
        let x = r.borrow();
        (!x.is_unbound()).then(|| x.clone())
    }
}
impl Env {
    pub fn local_cells(info: &abi::Code, vars: &V) -> V {
        let classdict = info
            .class_body
            .as_ref()
            .is_some_and(|body| body.classdict_cell);
        if info.cellvars.is_empty() && !classdict {
            return V::NONE;
        }
        let cells = V::local_storage();
        if classdict {
            cells.put("__classdict__", V::cell(vars.clone()))
        }
        for name in &info.cellvars {
            let initial = if info.scope == abi::Scope::Class && name == "__classdict__" {
                vars.clone()
            } else if info.scope == abi::Scope::Class {
                V::UNBOUND
            } else {
                vars.remove(name).unwrap_or(V::UNBOUND)
            };
            cells.put(name, V::cell(initial));
        }
        cells
    }
    fn own_cell(&self, n: &str) -> Option<V> {
        if self.cells.is_none() {
            None
        } else {
            self.cells.attr(n)
        }
    }
    pub fn cell(&self, n: &str) -> Option<V> {
        let mut e = self;
        loop {
            if let Some(c) = e.own_cell(n) {
                return Some(c);
            }
            let Some(Obj::Env(parent)) = e.parent.obj() else {
                return None;
            };
            e = parent;
        }
    }
    pub fn local(&self, n: &str) -> Option<V> {
        if let Some(cell) = self.own_cell(n) {
            return cell.cell_value();
        }
        self.vars.attr(n)
    }
}

fn free_error(name: &str) -> V {
    err(
        "NameError",
        format!(
            "cannot access free variable '{name}' where it is not associated with a value in enclosing scope"
        ),
    )
}
fn local_error(name: &str) -> V {
    err(
        "UnboundLocalError",
        format!("cannot access local variable '{name}' where it is not associated with a value"),
    )
}

impl Vm {
    // Drop unrelated locals, including any other cells owned by the same
    // parent. A global namespace, type-parameter scope, or annotation-class
    // namespace is the only dictionary observable by reference.
    pub fn capture(&self, env: &V, names: &[String], thunk: bool) -> V {
        if env.is_none() {
            return V::NONE;
        }
        let e = env.as_env();
        if e.code < CAPTURE && self.program.functions[e.code as usize].scope == abi::Scope::Module {
            return env.clone();
        }
        let parent = self.capture(&e.parent, names, thunk);
        let class =
            e.code < CAPTURE && self.program.functions[e.code as usize].scope == abi::Scope::Class;
        let mut cells = V::NONE;
        if !e.cells.is_none() {
            for name in names {
                if let Some(cell) = e.cells.attr(name) {
                    if cells.is_none() {
                        cells = V::dict();
                    }
                    cells.put(name, cell);
                }
            }
        }
        if class
            && thunk
            && let Some(cell) = e.own_cell("__classdict__")
        {
            if cells.is_none() {
                cells = V::dict()
            }
            cells.put("__classdict__", cell)
        }
        let keep = e.code == TYPES || class && thunk;
        if cells.is_none() && !keep {
            return parent;
        }
        let vars = if keep { e.vars.clone() } else { V::NONE };
        let code = if keep { e.code } else { CAPTURE };
        V::new(Obj::Env(Env {
            vars,
            cells,
            code,
            globals: e.globals.clone(),
            builtins: e.builtins.clone(),
            parent,
        }))
    }
    pub fn locals_snapshot(&self, scope: &Env) -> Py {
        let out = scope.vars.copy_namespace()?;
        let info = &self.program.functions[scope.code as usize];
        for name in info.cellvars.iter().chain(&info.freevars) {
            if let Some(x) = scope.cell(name).and_then(|v| v.cell_value()) {
                out.put(name, x)
            }
        }
        Ok(out)
    }
    fn load_cell(&mut self, cell: &V, name: &str, local: bool) -> Py {
        let Some(v) = cell.cell_value() else {
            return Err(if local {
                local_error(name)
            } else {
                free_error(name)
            });
        };
        if matches!(v.obj(), Some(Obj::Lazy(..))) {
            let resolved = self.resolve_lazy(&v)?;
            if let Some(Obj::Cell(slot)) = cell.obj() {
                slot.replace(resolved.clone());
            }
            return Ok(resolved);
        }
        Ok(v)
    }
    pub fn namespace_get(&mut self, vars: &V, name: &str) -> Py<Option<V>> {
        if vars.is_dict() {
            return Ok(vars.attr(name));
        }
        match self.get_item(vars, &V::str(name)) {
            Ok(v) => Ok(Some(v)),
            Err(e) if self.subtype(&self.type_of(&e)?, &self.classes["KeyError"]) => Ok(None),
            Err(e) => Err(e),
        }
    }
    pub fn namespace_set(&mut self, vars: &V, name: &str, value: V) -> Py {
        if matches!(vars.obj(), Some(Obj::Dict(_, false))) {
            vars.put(name, value);
            return ok();
        }
        self.set_item(vars, &V::str(name), &value)
    }
    fn load_name(&mut self, vars: &V, name: &str, value: V) -> Py {
        if name == "__annotations__" && value.is_dict() {
            return self.resolve_annotations(&value);
        }
        if matches!(value.obj(), Some(Obj::Lazy(..))) {
            let resolved = self.resolve_lazy(&value)?;
            self.namespace_set(vars, name, resolved.clone())?;
            return Ok(resolved);
        }
        Ok(value)
    }
    pub fn load(&mut self, frame: &Frame, name: &str) -> Py {
        let mut current = &frame.env;
        while let Some(Obj::Env(scope)) = current.obj() {
            if scope.code == TYPES {
                if let Some(v) = scope.vars.attr(name) {
                    return Ok(v);
                }
            } else if scope.code == CAPTURE {
                if let Some(cell) = scope.own_cell(name) {
                    return self.load_cell(&cell, name, false);
                }
            } else {
                let code = &self.program.functions[scope.code as usize];
                if code.globals.iter().any(|x| x == name) {
                    break;
                }
                let class = code.scope == abi::Scope::Class;
                if !code.nonlocals.iter().any(|x| x == name) {
                    if (!class || !frame.env.identical(current))
                        && let Some(cell) = scope.own_cell(name)
                    {
                        return self.load_cell(&cell, name, frame.env.identical(current));
                    }
                    let local =
                        code.scope != abi::Scope::Module && code.locals.iter().any(|x| x == name);
                    let vars = if class {
                        scope
                            .own_cell("__classdict__")
                            .and_then(|c| c.cell_value())
                            .unwrap_or_else(|| scope.vars.clone())
                    } else {
                        scope.vars.clone()
                    };
                    let found = if class {
                        self.namespace_get(&vars, name)?
                    } else {
                        vars.attr(name)
                    };
                    if let Some(v) = found
                        && !v.is_unbound()
                    {
                        return self.load_name(&vars, name, v);
                    }
                    if local {
                        if class {
                            break;
                        }
                        return Err(if frame.env.identical(current) {
                            local_error(name)
                        } else {
                            free_error(name)
                        });
                    }
                }
            }
            current = &scope.parent;
        }
        if let Some(v) = self.namespace_get(frame.globals(), name)? {
            return self.load_name(frame.globals(), name, v);
        }
        self.frame_builtin(frame, name)
    }
    pub(crate) fn frame_builtin(&mut self, frame: &Frame, name: &str) -> Py {
        let builtins = &frame.env.as_env().builtins;
        if builtins.identical(&self.builtins) {
            return self.resolve_builtin(name);
        }
        self.get_item(builtins, &V::str(name)).map_err(|e| {
            if e.is_err("KeyError") {
                fault::undefined_name(name)
            } else {
                e
            }
        })
    }

    // A write target is either a shared cell or a namespace. Assignment
    // expressions in comprehensions skip the implicit comprehension locals.
    fn target(&self, frame: &Frame, name: &str, outer: bool) -> Py {
        let env = frame.env.as_env();
        let code = &self.program.functions[env.code as usize];
        if outer {
            return Ok(env
                .parent
                .as_env()
                .cell(name)
                .unwrap_or_else(|| env.globals.clone()));
        }
        if code.globals.iter().any(|n| n == name) {
            return Ok(env.globals.clone());
        }
        if code.nonlocals.iter().any(|n| n == name) {
            return env
                .parent
                .as_env()
                .cell(name)
                .ok_or_else(|| free_error(name));
        }
        if code.scope != abi::Scope::Class
            && let Some(cell) = env.own_cell(name)
        {
            return Ok(cell);
        }
        Ok(env.vars.clone())
    }
    pub fn store(&mut self, frame: &Frame, name: &str, x: &V, outer: bool) -> Py {
        let target = self.target(frame, name, outer)?;
        if let Some(Obj::Cell(slot)) = target.obj() {
            slot.replace(x.clone());
        } else {
            self.namespace_set(&target, name, x.clone())?;
        }
        ok()
    }
    pub fn unbind(&mut self, frame: &Frame, name: &str, check: bool) -> Py {
        let target = self.target(frame, name, false)?;
        let found = if let Some(Obj::Cell(slot)) = target.obj() {
            !slot.replace(V::UNBOUND).is_unbound()
        } else if target.is_dict() {
            target.remove(name).is_some()
        } else {
            match self.del_item(&target, &V::str(name)) {
                Ok(_) => true,
                Err(e) if self.subtype(&self.type_of(&e)?, &self.classes["KeyError"]) => false,
                Err(e) => return Err(e),
            }
        };
        if check && !found {
            let code = &self.program.functions[frame.code as usize];
            if code.nonlocals.iter().any(|n| n == name) {
                return Err(free_error(name));
            }
            if code.scope == abi::Scope::Function && code.locals.iter().any(|n| n == name) {
                return Err(local_error(name));
            }
            return Err(fault::undefined_name(name));
        }
        ok()
    }
}
