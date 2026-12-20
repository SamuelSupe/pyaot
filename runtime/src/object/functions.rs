//! Native function metadata is separate from its writable user dictionary.
//! Code objects expose signature and location data only. There is no bytecode.
use super::*;
impl Function {
    pub(super) fn set_metadata(&self, n: &str, v: &V) -> Py<bool> {
        match n {
            "__dict__" => {
                if !matches!(v.storage().obj(), Some(Obj::Dict(_, false))) {
                    return Err(ty("__dict__ must be set to a dictionary"));
                }
                self.attrs.replace(v.clone());
                return Ok(true);
            }
            "__name__" | "__qualname__" if v.text().is_none() => {
                return Err(ty(format!("{n} must be a string")));
            }
            "__defaults__" if !v.is_none() && !matches!(v.obj(), Some(Obj::Tuple(_))) => {
                return Err(ty("__defaults__ must be a tuple or None"));
            }
            "__type_params__" if !matches!(v.obj(), Some(Obj::Tuple(_))) => {
                return Err(ty("__type_params__ must be a tuple"));
            }
            "__kwdefaults__" | "__annotations__"
                if !v.is_none() && !matches!(v.obj(), Some(Obj::Dict(_, false))) =>
            {
                return Err(ty(format!("{n} must be set to a dict object")));
            }
            "__annotate__" => {
                if !v.is_none() {
                    if !matches!(
                        v.obj(),
                        Some(
                            Obj::Native(_)
                                | Obj::Function(_)
                                | Obj::Partial(..)
                                | Obj::Bound(..)
                                | Obj::Class(_)
                                | Obj::Instance { .. }
                        )
                    ) {
                        return Err(ty("__annotate__ must be callable or None"));
                    }
                    self.metadata.remove("__annotations__");
                }
            }
            "__globals__" | "__builtins__" | "__closure__" => {
                return Err(err("AttributeError", "readonly attribute"));
            }
            "__name__" | "__qualname__" | "__defaults__" | "__module__" | "__kwdefaults__"
            | "__annotations__" | "__type_params__" | "__doc__" => {}
            _ => return Ok(false),
        }
        if n == "__annotations__" {
            self.metadata.put("__annotate__", V::NONE)
        }
        self.metadata.put(
            n,
            if n == "__annotations__" && v.is_none() {
                V::dict()
            } else {
                v.clone()
            },
        );
        Ok(true)
    }
}
impl Vm {
    fn source_names(&self, ids: &[u32]) -> V {
        V::tuple(
            ids.iter()
                .map(|&id| V::str(self.program.names[id as usize]))
                .collect(),
        )
    }
    pub fn code_edges(&self, obj: &V) -> Py {
        let Some(Obj::Code { index, .. }) = obj.obj() else {
            return Err(ty("expected a code object"));
        };
        Ok(V::tuple(
            self.program.functions[*index as usize]
                .edges
                .iter()
                .map(|row| V::tuple(row.map(|x| V::int(x.into())).to_vec()))
                .collect(),
        ))
    }
    pub fn code_reads(&self, obj: &V) -> Py {
        let Some(Obj::Code { index, .. }) = obj.obj() else {
            return Err(ty("expected a code object"));
        };
        let code = &self.program.functions[*index as usize];
        Ok(V::tuple(vec![
            self.source_names(&code.global_reads),
            self.source_names(&code.attr_reads),
        ]))
    }

    pub fn code_object(&self, index: u32) -> V {
        self.code_cache[index as usize]
            .get_or_init(|| {
                allocations::code_metadata(|| {
                    let code = &self.program.functions[index as usize];
                    let sig = &code.signature;
                    let attrs = V::dict();
                    attrs.put("co_name", V::str(&code.name));
                    attrs.put("co_qualname", V::str(&code.qualname));
                    attrs.put(
                        "co_filename",
                        V::str(self.base.join(&code.file).to_string_lossy()),
                    );
                    attrs.put("co_firstlineno", V::int(code.line.into()));
                    attrs.put("co_argcount", V::int(sig.positional.len() as i64));
                    attrs.put("co_posonlyargcount", V::int(sig.pos_only as i64));
                    attrs.put("co_kwonlyargcount", V::int(sig.keyword_only.len() as i64));
                    let mut flags =
                        if matches!(code.scope, abi::Scope::Function | abi::Scope::Comprehension) {
                            3
                        } else {
                            0
                        };
                    if sig.vararg.is_some() {
                        flags |= 4
                    }
                    if sig.kwarg.is_some() {
                        flags |= 8
                    }
                    if code.qualname.contains(".<locals>.") {
                        flags |= 16
                    }
                    if code.scope == abi::Scope::Function {
                        if code.doc.is_some() {
                            flags |= 0x4000000
                        }
                        if code
                            .qualname
                            .rsplit_once('.')
                            .is_some_and(|(parent, _)| !parent.ends_with("<locals>"))
                        {
                            flags |= 0x8000000
                        }
                    }
                    flags |= match (code.generator, code.coroutine) {
                        (true, true) => 512,
                        (true, false) => 32,
                        (false, true) => 128,
                        _ => 0,
                    };
                    attrs.put("co_flags", V::int(flags));
                    attrs.put(
                        "co_cellvars",
                        V::tuple(code.cellvars.iter().map(V::str).collect()),
                    );
                    attrs.put(
                        "co_freevars",
                        V::tuple(code.freevars.iter().map(V::str).collect()),
                    );
                    attrs.put("co_names", self.source_names(&code.names));
                    let constants = code
                        .constants
                        .iter()
                        .map(|value| match *value {
                            abi::SourceConstant::Literal(i) => self.constant(i as usize).clone(),
                            abi::SourceConstant::Child(i) => self.code_object(i),
                        })
                        .collect();
                    attrs.put("co_consts", V::tuple(constants));
                    let mut names = sig.parameters().map(String::as_str).collect::<Vec<_>>();
                    for var in code
                        .local_order
                        .iter()
                        .map(|&id| self.program.names[id as usize])
                        .chain(code.locals.iter().map(String::as_str))
                    {
                        if !names.contains(&var) && !code.cellvars.iter().any(|name| name == var) {
                            names.push(var)
                        }
                    }
                    if code.annotation_text.is_some() {
                        attrs.put("co_argcount", V::int(1));
                        attrs.put("co_posonlyargcount", V::int(1));
                        attrs.put("co_nlocals", V::int(1));
                        attrs.put("co_varnames", V::tuple(vec![V::str("format")]));
                        return V::new(Obj::Code { index, attrs });
                    }
                    attrs.put("co_nlocals", V::int(names.len() as i64));
                    attrs.put(
                        "co_varnames",
                        V::tuple(names.into_iter().map(V::str).collect()),
                    );
                    V::new(Obj::Code { index, attrs })
                })
            })
            .clone()
    }

    pub fn code_positions(&mut self, obj: &V, name: &str, args: &[V], kw: &Kw) -> Py {
        arity(name, args, 0, 0)?;
        no_kw(name, kw)?;
        let Some(Obj::Code { index, attrs }) = obj.obj() else {
            return Err(ty("expected a code object"));
        };
        let code = &self.program.functions[*index as usize];
        if name == "co_branches" {
            let values = code
                .edges
                .windows(2)
                .filter_map(|pair| match pair {
                    [[from, 2, left], [_, 3, right]] => Some(V::tuple(
                        [from, left, right]
                            .map(|n| V::int(i64::from(*n) * 2))
                            .into(),
                    )),
                    _ => None,
                })
                .collect();
            return self.iter(&V::tuple(values));
        }
        let delta = attrs
            .attr("co_firstlineno")
            .map(|v| v.as_i64())
            .transpose()?
            .unwrap_or(i64::from(code.line))
            - i64::from(code.line);
        let values = code
            .positions
            .iter()
            .enumerate()
            .map(|(i, &[line, end, col, last])| {
                let first = V::int(i64::from(line) + delta);
                if name == "co_lines" {
                    let at = i as i64 * 2;
                    V::tuple(vec![V::int(at), V::int(at + 2), first])
                } else {
                    V::tuple(vec![
                        first,
                        V::int(i64::from(end) + delta),
                        V::int(col.into()),
                        V::int(last.into()),
                    ])
                }
            })
            .collect();
        self.iter(&V::tuple(values))
    }
    pub(super) fn function_attribute(&mut self, f: &Function, n: &str) -> Py<Option<V>> {
        if let Some(v) = f.metadata.attr(n) {
            if n == "__annotations__" && v.is_dict() {
                return self.resolve_annotations(&v).map(Some);
            }
            return Ok(Some(v));
        }
        match n {
            "__annotations__" => {
                let annotate = f.metadata.attr("__annotate__").unwrap_or_default();
                let annotations = if annotate.is_none() {
                    V::dict()
                } else {
                    self.evaluate_annotations(&annotate)?
                };
                // A user hook can assign this attribute reentrantly.
                if let Some(assigned) = f.metadata.attr(n) {
                    return Ok(Some(assigned));
                }
                f.metadata.put(n, annotations.clone());
                Ok(Some(annotations))
            }
            "__globals__" => Ok(Some(f.closure.borrow().as_env().globals.clone())),
            "__builtins__" => Ok(Some(f.closure.borrow().as_env().builtins.clone())),
            "__code__" => {
                let index = f.code.get();
                let out = self.code_object(index);
                f.metadata.put(n, out.clone());
                Ok(Some(out))
            }
            _ => Ok(None),
        }
    }
}

impl Vm {
    // A Code value can only name a function produced by this AOT compilation.
    // Closure slots follow the compiled free-variable order, not source names.
    fn closure_for_code(&self, index: u32, globals: V, builtins: V, tuple: &V) -> Py {
        let code = &self.program.functions[index as usize];
        let items = match tuple.obj() {
            Some(Obj::Tuple(v)) => v.as_slice(),
            _ if tuple.is_none() && code.freevars.is_empty() => &[],
            _ => return Err(ty("arg 5 (closure) must be tuple")),
        };
        if items.len() != code.freevars.len() {
            return Err(value_error(format!(
                "{} requires closure of length {}, not {}",
                code.name,
                code.freevars.len(),
                items.len()
            )));
        }
        let cells = V::dict();
        for (key, item) in code.freevars.iter().zip(items) {
            if !matches!(item.obj(), Some(Obj::Cell(_))) {
                return Err(ty(format!(
                    "arg 5 (closure) expected cell, found {}",
                    item.type_name()
                )));
            }
            cells.put(key, item.clone());
        }
        Ok(V::new(Obj::Env(Env {
            code: closure::CAPTURE,
            globals,
            builtins,
            cells,
            vars: V::NONE,
            parent: V::NONE,
        })))
    }
    pub fn function_from_code(&mut self, args: &[V], kw: &Kw) -> Py {
        let [code, globals, name, defaults, closure, kwdefaults] = named(
            "function",
            args,
            kw,
            [
                "code",
                "globals",
                "name",
                "argdefs",
                "closure",
                "kwdefaults",
            ],
            2,
        )?;
        let code = code.unwrap();
        let Some(Obj::Code { index, attrs }) = code.obj() else {
            return Err(ty("function() argument 'code' must be a code object"));
        };
        let globals = globals.unwrap();
        if !matches!(globals.storage().obj(), Some(Obj::Dict(_, false))) {
            return Err(ty("function() argument 'globals' must be a dict"));
        }
        let tuple = closure.cloned().unwrap_or_default();
        let mut builtins = globals
            .attr("__builtins__")
            .unwrap_or_else(|| self.builtins.clone());
        if let Some(Obj::Module { attrs, .. }) = builtins.obj() {
            builtins = attrs.clone()
        }
        let closure = self.closure_for_code(*index, globals.clone(), builtins, &tuple)?;
        let metadata = V::dict();
        let info = &self.program.functions[*index as usize];
        let name = name
            .filter(|n| !n.is_none())
            .cloned()
            .unwrap_or_else(|| attrs.attr("co_name").unwrap());
        name.as_str()?;
        metadata.put("__name__", name);
        metadata.put("__qualname__", attrs.attr("co_qualname").unwrap());
        metadata.put("__module__", globals.attr("__name__").unwrap_or_default());
        metadata.put("__doc__", info.doc.as_ref().map(V::str).unwrap_or_default());
        metadata.put("__code__", code.clone());
        metadata.put("__closure__", tuple);
        metadata.put("__type_params__", V::tuple(vec![]));
        metadata.put("__annotate__", V::NONE);
        let f = Function {
            code: Cell::new(*index),
            closure: RefCell::new(closure),
            metadata,
            attrs: RefCell::new(V::dict()),
        };
        if defaults
            .is_some_and(|v| !v.is_none() && !matches!(v.storage().obj(), Some(Obj::Tuple(_))))
        {
            return Err(ty("arg 4 (argdefs) must be tuple or None"));
        }
        if kwdefaults.is_some_and(|v| {
            !v.is_none() && !matches!(v.storage().obj(), Some(Obj::Dict(_, false)))
        }) {
            return Err(ty("arg 6 (kwdefaults) must be dict or None"));
        }
        f.set_metadata("__defaults__", defaults.unwrap_or(&V::NONE))?;
        f.set_metadata("__kwdefaults__", kwdefaults.unwrap_or(&V::NONE))?;
        Ok(V::new(Obj::Function(f)))
    }
    pub(super) fn assign_code(&mut self, f: &Function, v: &V) -> Py {
        let Some(Obj::Code { index, .. }) = v.obj() else {
            return Err(ty("__code__ must be set to a code object"));
        };
        let kind = |c: &abi::Code| (c.generator, c.coroutine);
        if kind(&self.program.functions[f.code.get() as usize])
            != kind(&self.program.functions[*index as usize])
        {
            self.warn(
                "DeprecationWarning",
                "Assigning a code object of non-matching type is deprecated",
                1,
            )?;
        }
        let old = &self.program.functions[f.code.get() as usize];
        let new = &self.program.functions[*index as usize];
        if old.freevars.len() != new.freevars.len() {
            return Err(value_error(format!(
                "{}() requires a code object with {} free vars, not {}",
                old.name,
                old.freevars.len(),
                new.freevars.len()
            )));
        }
        if old.freevars != new.freevars {
            let globals = f.closure.borrow().as_env().globals.clone();
            let tuple = f.metadata.attr("__closure__").unwrap_or_default();
            let builtins = f.closure.borrow().as_env().builtins.clone();
            let closure = self.closure_for_code(*index, globals, builtins, &tuple)?;
            f.closure.replace(closure);
        }
        f.code.set(*index);
        f.metadata.put("__code__", v.clone());
        ok()
    }
    pub fn code_replace(&self, o: &V, args: &[V], kw: &Kw) -> Py {
        arity("replace", args, 0, 0)?;
        let Some(Obj::Code { index, attrs }) = o.obj() else {
            return Err(ty("expected a code object"));
        };
        let copy = attrs.copy_namespace()?;
        for (n, v) in kw {
            match n.as_str() {
                "co_flags" => {
                    let changed = attrs.attr(n).unwrap().as_i64()? ^ v.as_i64()?;
                    if changed != 0
                        && (changed != 256 || !self.program.functions[*index as usize].generator)
                    {
                        return Err(unsupported(
                            "changing native calling conventions via code.replace",
                        ));
                    }
                }
                "co_firstlineno" => {
                    if v.as_i64()? < 0 {
                        return Err(value_error("co_firstlineno must be positive"));
                    }
                }
                "co_name" | "co_qualname" | "co_filename" => {
                    v.as_str()?;
                }
                "co_code" | "co_consts" | "co_exceptiontable" => {
                    return Err(unsupported(
                        "native functions do not support bytecode replacement",
                    ));
                }
                _ => return Err(ty(format!("invalid keyword argument for replace(): {n}"))),
            }
            copy.put(n, v.clone());
        }
        Ok(V::new(Obj::Code {
            index: *index,
            attrs: copy,
        }))
    }
}

impl Vm {
    pub(super) fn native_doc(&self, name: &str) -> Option<&'static str> {
        Some(match name {
            "@coroutine:send" => {
                "Send a value into coroutine. Resume execution up to the next suspension."
            }
            "@coroutine:throw" => {
                "Raise an exception in coroutine at its current suspension point."
            }
            "@coroutine:close" => "Raise GeneratorExit inside coroutine and release its frame.",
            "abs" => "abs(x, /)\n\nReturn the absolute value of x.",
            "all" => "all(iterable, /)\n\nReturn True unless an element is false.",
            "any" => "any(iterable, /)\n\nReturn True if at least one element is true.",
            "ascii" => "ascii(obj, /)\n\nReturn repr(obj) with non-ASCII characters escaped.",
            "bin" => "bin(number, /)\n\nReturn a base-2 integer literal.",
            "callable" => "callable(obj, /)\n\nCheck whether obj supports calls.",
            "chr" => "chr(i, /)\n\nReturn the character with code point i.",
            "dir" => "dir([object])\n\nList names accessible in this scope or on object.",
            "divmod" => "divmod(x, y, /)\n\nReturn the floor quotient and remainder as a pair.",
            "format" => {
                "format(value, format_spec='', /)\n\nFormat value using its type's formatting protocol."
            }
            "getattr" => "getattr(object, name[, default], /)\n\nRead a named attribute.",
            "hasattr" => "hasattr(obj, name, /)\n\nTest whether reading an attribute succeeds.",
            "hash" => "hash(obj, /)\n\nReturn an integer hash for a hashable object.",
            "hex" => "hex(number, /)\n\nReturn a base-16 integer literal.",
            "id" => "id(obj, /)\n\nReturn an integer identifying obj during its lifetime.",
            "input" => "input(prompt='', /)\n\nRead a line of text and remove its final newline.",
            "isinstance" => {
                "isinstance(obj, class_or_tuple, /)\n\nTest whether obj is an instance of any specified type."
            }
            "issubclass" => {
                "issubclass(cls, class_or_tuple, /)\n\nTest whether cls derives from any specified type."
            }
            "iter" => "iter(obj, /) or iter(callable, sentinel, /)\n\nMake an iterator.",
            "len" => "len(obj, /)\n\nReturn the number of items in obj.",
            "max" => {
                "max(iterable, /, *, default, key=None) or max(x, y, /, *args, key=None)\n\nReturn the first largest item."
            }
            "min" => {
                "min(iterable, /, *, default, key=None) or min(x, y, /, *args, key=None)\n\nReturn the first smallest item."
            }
            "next" => {
                "next(iterator[, default], /)\n\nRead one item from an iterator, optionally providing an exhaustion value."
            }
            "oct" => "oct(number, /)\n\nReturn a base-8 integer literal.",
            "ord" => "ord(c, /)\n\nReturn a character code point or a single byte's integer value.",
            "pow" => "pow(base, exp, mod=None)\n\nRaise base to exp, optionally modulo mod.",
            "print" => {
                "print(*args, sep=' ', end='\\n', file=None, flush=False)\n\nWrite the arguments as text to a stream."
            }
            "repr" => "repr(obj, /)\n\nReturn a printable representation of obj.",
            "round" => {
                "round(number, ndigits=None)\n\nRound a number to the given number of decimal places."
            }
            "setattr" => "setattr(obj, name, value, /)\n\nAssign a named attribute.",
            "sorted" => {
                "sorted(iterable, /, *, key=None, reverse=False)\n\nReturn a new list in stable sorted order."
            }
            "sum" => "sum(iterable, /, start=0)\n\nAdd the elements of iterable to start.",
            "vars" => "vars([object])\n\nReturn locals or the object's attribute dictionary.",
            _ => return None,
        })
    }
}

impl Vm {
    pub(super) fn native_signature(&self, name: &str) -> Option<&'static str> {
        // Metadata only. A row never registers a module or makes a name callable.
        const SIGNATURES: &[(&str, &str)] = include!("signatures.inc");
        let alias;
        let name = if let Some(part) = name.strip_prefix("math.integer.") {
            alias = format!("math.{part}");
            alias.as_str()
        } else {
            name
        };
        SIGNATURES
            .binary_search_by_key(&name, |&(key, _)| key)
            .ok()
            .map(|i| SIGNATURES[i].1)
    }
}
