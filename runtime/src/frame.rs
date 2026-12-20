use super::*;
pub type Native = extern "C" fn(&mut Vm, &mut Frame, *mut V, u32) -> V;
pub struct Frame {
    pub id: u64,
    pub reflected: V,
    pub code: u32,
    pub env: V,
    pub fun: V,
    pub position: u32,
    pub last_statement: u32,
    pub last_line: Option<(u32, u32)>,
    pub pc: u32,
    pub pending: V,
    pub caught: Vec<V>,
    pub incoming: Py,
    pub delegated: V,
    pub suspended_on: V,
    pub outer_iter: V,
    pub class_annotations: V,
}
impl Frame {
    pub fn visit(&self, mut f: impl FnMut(&V)) {
        for v in [
            &self.reflected,
            &self.env,
            &self.fun,
            &self.pending,
            &self.delegated,
            &self.suspended_on,
            &self.outer_iter,
            &self.class_annotations,
        ] {
            f(v)
        }
        f(match &self.incoming {
            Ok(v) | Err(v) => v,
        });
        self.caught.iter().for_each(f);
    }
    pub fn vars(&self) -> &V {
        &self.env.as_env().vars
    }
    pub fn globals(&self) -> &V {
        &self.env.as_env().globals
    }
}

impl Vm {
    pub fn activation(&mut self, code: u32, env: V, fun: V) -> Activation {
        let meta = &self.program.functions[code as usize];
        self.next_frame += 1;
        let frame = Frame {
            id: self.next_frame,
            reflected: V::NONE,
            code,
            env,
            fun,
            position: 0,
            last_statement: 0,
            last_line: None,
            pc: 0,
            pending: V::NONE,
            caught: vec![],
            incoming: ok(),
            delegated: V::NONE,
            suspended_on: V::NONE,
            outer_iter: V::NONE,
            class_annotations: V::NONE,
        };
        Activation {
            frame,
            registers: vec![V::NONE; meta.slots as usize].into_boxed_slice(),
        }
    }
    pub fn invoke(&mut self, state: &mut Activation) -> Py {
        self.invoke_owned(state, &V::NONE)
    }
    pub fn invoke_owned(&mut self, state: &mut Activation, owner: &V) -> Py {
        if self.stack.len() >= self.recursion_limit || self.stack_exhausted() {
            return Err(err("RecursionError", "maximum recursion depth exceeded"));
        }
        let frame = &mut state.frame;
        let base = self.handled.len();
        self.handled.append(&mut frame.caught);
        let pc = std::mem::replace(&mut frame.pc, 0);
        self.reset_local_monitoring(frame.code);
        self.stack.push(core::StackEntry {
            id: frame.id,
            owner: owner.clone(),
            reflected: frame.reflected.clone(),
            env: frame.env.clone(),
            fun: frame.fun.clone(),
            code: frame.code,
            position: frame.position,
        });
        if allocations::enabled() {
            allocations::enter(frame.code, frame.position)
        }
        if self.signals.dumps.active {
            let code = &self.program.functions[frame.code as usize];
            signals::dump::site(
                self.stack.len(),
                frame.code,
                code.positions
                    .get(frame.position as usize)
                    .map_or(code.line, |p| p[0]),
            );
            signals::dump::depth(self.stack.len());
        }
        let entry = self.entries[frame.code as usize];
        let mut ret = if self.tracing.active()
            && let Err(e) = self.monitor_enter(frame, pc)
        {
            self.record(frame, e, "Trace")
        } else {
            entry(self, frame, state.registers.as_mut_ptr(), pc)
        };
        // The final native operation may drop the last reference to a
        // suspended generator. Run its cleanup with the caller still active.
        gc::check(self);
        if self.tracing.active()
            && let Err(e) = self.monitor_leave(frame, &ret)
        {
            frame.pc = 0;
            ret = self.record(frame, e, "Trace")
        }
        if allocations::enabled() {
            allocations::leave()
        }
        let active = self.stack.pop().expect("unbalanced native call stack");
        if self.signals.dumps.active {
            signals::dump::depth(self.stack.len())
        }
        frame.reflected = active.reflected;
        // The traceback references the failing instruction. A frame can
        // have executed more Python statements before the exception escaped.
        if ret.id() == abi::ERROR {
            frame.position = frame.last_statement;
            if let Some(f) = frame.pending.fault()
                && let Some(site) = f
                    .trace
                    .borrow_mut()
                    .last_mut()
                    .filter(|s| s.frame == frame.id)
            {
                site.stopped = Some(frame.position);
            }
        }
        if let Some(attrs) = frame.reflected.attrs() {
            let code = &self.program.functions[frame.code as usize];
            attrs.put(
                "f_lineno",
                V::int(code.positions[frame.position as usize][0].into()),
            );
            attrs.put("f_lasti", V::int(i64::from(frame.position) * 2));
            if matches!(code.scope, abi::Scope::Function | abi::Scope::Comprehension) {
                attrs.put("f_locals", frame.env.locals_proxy());
            }
            if code.generator || code.coroutine {
                attrs.put("f_back", V::NONE);
            } else if frame.reflected.downgrade().strong_count() > 1 {
                attrs.put("f_back", self.previous_frame(self.stack.len())?);
            }
        }
        if self.handled.len() > base {
            frame.caught = self.handled.split_off(base);
        }
        if ret.id() == abi::ERROR {
            let error = std::mem::take(&mut frame.pending);
            if error.is_none() {
                return Err(unsupported("native error without exception"));
            }
            Err(error)
        } else {
            Ok(ret)
        }
    }
    pub fn add_traceback_frame(&self, fr: &mut Frame, exc: &Fault, explicit: bool) {
        let mut trace = exc.trace.borrow_mut();
        let mut meta = &self.program.functions[fr.code as usize];
        let mut position = fr.position;
        let mut frame = fr.id;
        let mut scope = &fr.env;
        let mut active = self.stack.iter().rev();
        let mut site = active.next().filter(|s| s.id == fr.id);
        // A comprehension uses a native helper but has no separate
        // traceback frame. Keep the precise failing expression.
        while site.is_some() && meta.scope == abi::Scope::Comprehension && !meta.generator {
            let Some(parent) = active.next() else { break };
            let outer = &self.program.functions[parent.code as usize];
            let span = meta.positions[position as usize];
            let Some(index) = outer.positions.iter().position(|p| *p == span) else {
                break;
            };
            frame = parent.id;
            scope = &parent.env;
            position = index as u32;
            meta = outer;
            site = Some(parent);
        }
        if explicit || trace.last().is_none_or(|p| p.frame != frame) {
            if frame == fr.id {
                fr.last_statement = position;
            }
            let line = meta.positions[position as usize][0];
            let scope = site
                .filter(|f| !f.reflected.is_none())
                .map_or(scope, |f| &f.reflected)
                .clone();
            trace.push(fault::Location {
                stopped: None,
                file: meta.file.clone(),
                name: meta.name.clone(),
                line,
                lasti: i64::from(position) * 2,
                frame,
                scope,
            });
        }
    }
    pub fn chain_exception(e: &V, active: &V) {
        if active.is_none() || active.identical(e) {
            return;
        }
        let Some(exc) = e.fault() else { return };
        // Raising an earlier exception inside its own handler chain must
        // disconnect the back edge before setting __context__.
        let mut seen = HashSet::new();
        let mut previous = active.clone();
        while let Some(parent) = previous.fault() {
            if !seen.insert(previous.id()) {
                break;
            }
            let next = parent.context.borrow().clone();
            if next.identical(e) {
                parent.context.replace(V::NONE);
                break;
            }
            previous = next;
        }
        exc.context.replace(active.clone());
    }
    pub fn record(&mut self, fr: &mut Frame, e: V, op: &str) -> V {
        if let Some(exc) = e.fault() {
            let propagate = matches!(
                op,
                "Restore" | "Reraise" | "MergeGroup" | "EndCleanup" | "TakeError"
            );
            // Delegation can forward an exception already linked by an
            // ExitStack. Injection into a suspended frame is handled by resume.
            if !propagate
                && (op == "Raise" || exc.trace.borrow().is_empty())
                && let Some(active) = self.handled.last()
            {
                Self::chain_exception(&e, active);
            }
            if !propagate {
                self.add_traceback_frame(fr, exc, op == "Raise");
            }
            if e.is_unsupported() && self.unsupported.is_none() {
                self.unsupported = e.clone();
            }
            if op != "Trace"
                && (!propagate || op == "Reraise")
                && !e.is_unsupported()
                && let Err(hook_error) = self.monitor_event(
                    if propagate {
                        tracing::monitoring::RERAISE
                    } else {
                        tracing::monitoring::RAISE
                    },
                    std::slice::from_ref(&e),
                )
            {
                return self.record(fr, hook_error, "Trace");
            }
            if !propagate
                && op != "Trace"
                && self.tracing.lines()
                && !e.is_unsupported()
                && let Err(hook_error) = self.trace_exception(&e)
            {
                return self.record(fr, hook_error, "Trace");
            }
        }
        fr.pending = e;
        V::ERROR
    }
    pub fn function(
        &self,
        fr: &Frame,
        code: u32,
        defaults: V,
        annotations: V,
        types: &V,
        thunk: bool,
    ) -> Py {
        let info = &self.program.functions[code as usize];
        let attrs = V::dict();
        attrs.put("__name__", V::str(&info.name));
        attrs.put("__qualname__", V::str(&info.qualname));
        attrs.put(
            "__module__",
            fr.globals()
                .attr("__name__")
                .unwrap_or_else(|| V::str(&info.module)),
        );
        attrs.put("__doc__", info.doc.as_ref().map(V::str).unwrap_or_default());
        attrs.put("__annotate__", self.annotator(&annotations));
        // The annotation hook owns the unevaluated values. Only a read may cache
        // them, so replacing __annotate__ before that read discards the old hook.
        attrs.put(
            "__type_params__",
            if info.name == "<lambda>" || info.scope == abi::Scope::Comprehension || thunk {
                V::tuple(vec![])
            } else {
                self.param_tuple(types)
            },
        );
        let positional = info
            .signature
            .positional
            .iter()
            .filter_map(|n| defaults.remove(n))
            .collect::<Vec<_>>();
        attrs.put(
            "__defaults__",
            if info.annotation_text.is_some() {
                V::tuple(vec![V::int(1)])
            } else if positional.is_empty() {
                V::NONE
            } else {
                V::tuple(positional)
            },
        );
        attrs.put(
            "__kwdefaults__",
            if defaults.map().is_ok_and(|m| m.len() > 0) {
                defaults
            } else {
                V::NONE
            },
        );
        let closure = self.type_scope(self.capture(&fr.env, &info.freevars, thunk), types);
        let tuple = if info.freevars.is_empty() {
            V::NONE
        } else {
            V::tuple(
                info.freevars
                    .iter()
                    .map(|n| {
                        closure.as_env().cell(n).ok_or_else(|| {
                            unsupported(format!("unresolved closure cell {n} in {}", info.qualname))
                        })
                    })
                    .collect::<Py<Vec<_>>>()?,
            )
        };
        attrs.put("__closure__", tuple);
        Ok(V::new(Obj::Function(Function {
            code: Cell::new(code),
            closure: RefCell::new(closure),
            metadata: attrs,
            attrs: RefCell::new(V::dict()),
        })))
    }
    fn bind_parameter(&self, vars: &V, name: &str, value: V) {
        let mut cache = self.formal_names.borrow_mut();
        if !cache.contains_key(name) {
            cache.insert(
                name.to_owned(),
                allocations::code_metadata(|| self.intern_text(name, None)),
            );
        }
        let symbol = &cache[name];
        let Some(Obj::Str(key)) = symbol.obj() else {
            unreachable!()
        };
        vars.map().expect("activation namespace").put(
            Key::Str(key.shared()),
            symbol.clone(),
            value,
        );
    }
    pub fn user_call(&mut self, fun: &V, f: &Function, args: &[V], kw: &Kw) -> Py {
        self.call_with_cursor(fun, f, args, kw, None)
    }
    pub fn call_with_cursor(
        &mut self,
        fun: &V,
        f: &Function,
        args: &[V],
        kw: &Kw,
        cursor: Option<&V>,
    ) -> Py {
        let index = f.code.get();
        let c = &self.program.functions[index as usize];
        // Annotation bodies are linked functions. Keep the positional format
        // out of lexical locals so it cannot shadow the built-in format().
        let args = if c.annotation_text.is_some() {
            arity("annotation evaluator", args, 0, 1)?;
            no_kw("annotation evaluator", kw)?;
            if let Some(fmt) = args.first()
                && fmt.as_i64()? > 2
            {
                return Err(err("NotImplementedError", "unsupported annotation format"));
            }
            &[][..]
        } else {
            args
        };
        let sig = &c.signature;
        let name = || {
            f.metadata
                .attr("__qualname__")
                .and_then(|v| v.text().map(str::to_owned))
                .unwrap_or_else(|| c.qualname.clone())
        };
        let vars = V::local_storage();
        for (n, v) in sig.positional.iter().zip(args) {
            self.bind_parameter(&vars, n, v.clone())
        }
        let extra = args.get(sig.positional.len()..).unwrap_or_default();
        if let Some(n) = &sig.vararg {
            self.bind_parameter(&vars, n, V::tuple(extra.to_vec()));
        } else if !extra.is_empty() {
            let max = sig.positional.len();
            let defaults = f
                .metadata
                .attr("__defaults__")
                .and_then(|v| match v.storage().obj() {
                    Some(Obj::Tuple(values)) => Some(values.len()),
                    _ => None,
                })
                .unwrap_or(0);
            let expected = if defaults == 0 {
                max.to_string()
            } else {
                format!("from {} to {max}", max.saturating_sub(defaults))
            };
            let plural = if max == 1 && defaults == 0 { "" } else { "s" };
            let keyword = sig
                .keyword_only
                .iter()
                .filter(|k| kw.contains_key(k.as_str()))
                .count();
            let (supplied, verb) = if keyword > 0 {
                let kw_plural = if keyword == 1 { "" } else { "s" };
                (
                    format!(
                        "{} positional arguments (and {keyword} keyword-only argument{kw_plural})",
                        args.len()
                    ),
                    "were",
                )
            } else {
                (
                    args.len().to_string(),
                    if args.len() == 1 { "was" } else { "were" },
                )
            };
            return Err(ty(format!(
                "{}() takes {expected} positional argument{plural} but {supplied} {verb} given",
                name()
            )));
        }
        // str subclasses in **kwargs can run arbitrary Python during equality,
        // including replacing this function's code, dictionary and qualname.
        let parent = f.closure.borrow().clone();
        if kw.custom() {
            let signature = sig.clone();
            let label = c.qualname.clone();
            bind_keywords(&signature, kw, &vars, f, &label, |key, param| {
                self.equal(key, &V::str(param))
            })?;
        } else if !kw.is_empty() || sig.kwarg.is_some() {
            bind_keywords(sig, kw, &vars, f, &c.qualname, |_, _| unreachable!())?;
        }
        let c = &self.program.functions[index as usize];
        let sig = &c.signature;
        for (params, kind) in [
            (&sig.positional, "positional"),
            (&sig.keyword_only, "keyword-only"),
        ] {
            let mut missing = vec![];
            for (i, key) in params.iter().enumerate() {
                if vars.attr(key).is_none() {
                    let default = if kind == "keyword-only" {
                        f.metadata.attr("__kwdefaults__").and_then(|d| d.attr(key))
                    } else {
                        f.metadata.attr("__defaults__").and_then(|d| {
                            let Some(Obj::Tuple(xs)) = d.obj() else {
                                return None;
                            };
                            xs.len()
                                .checked_sub(params.len() - i)
                                .and_then(|j| xs.get(j).cloned())
                        })
                    };
                    if let Some(d) = default {
                        self.bind_parameter(&vars, key, d)
                    } else {
                        missing.push(format!("'{key}'"));
                    }
                }
            }
            if !missing.is_empty() {
                let n = missing.len();
                let plural = if n == 1 { "" } else { "s" };
                let label = f.metadata.attr("__qualname__");
                let name = label.as_ref().and_then(V::text).unwrap_or(&c.qualname);
                let names = if n > 2 {
                    format!("{}, and {}", missing[..n - 1].join(", "), missing[n - 1])
                } else {
                    missing.join(" and ")
                };
                return Err(ty(format!(
                    "{name}() missing {n} required {kind} argument{plural}: {names}"
                )));
            }
        }
        let (coroutine, generator, comprehension) = (
            c.coroutine,
            c.generator,
            c.scope == abi::Scope::Comprehension,
        );
        let env = V::new(Obj::Env(Env {
            code: index,
            cells: Env::local_cells(c, &vars),
            vars,
            builtins: parent.as_env().builtins.clone(),
            globals: parent.as_env().globals.clone(),
            parent,
        }));
        let mut state = self.activation(index, env, fun.clone());
        if comprehension {
            // .0 is the visible source. Advancing a previously acquired
            // iterator must not depend on later writes through f_locals.
            state.frame.outer_iter = if let Some(it) = cursor {
                it.clone()
            } else {
                let source = state
                    .frame
                    .vars()
                    .attr(".0")
                    .ok_or_else(|| ty("missing comprehension argument"))?;
                if coroutine && self.special(&source, "__aiter__")?.is_some() {
                    self.builtin_call("aiter", &[source], &Kw::new())?
                } else {
                    self.iter(&source)?
                }
            };
        }
        if generator || coroutine {
            let code = self.get_attr(fun, "__code__")?;
            let iterable_coroutine = generator
                && !coroutine
                && code
                    .attrs()
                    .and_then(|a| a.attr("co_flags"))
                    .is_some_and(|v| v.as_i64().is_ok_and(|flags| flags & 256 != 0));
            let names = RefCell::new([
                self.get_attr(fun, "__name__")?,
                self.get_attr(fun, "__qualname__")?,
            ]);
            return Ok(V::new(Obj::Generator(Box::new(Generator {
                frame_id: state.frame.id,
                code,
                names,
                origin: if coroutine && !generator {
                    self.origin()
                } else {
                    V::NONE
                },
                awaiting: Cell::new(false),
                iterable_coroutine,
                coroutine: coroutine && !generator,
                asynchronous: coroutine && generator,
                async_finalizer: RefCell::default(),
                running: Cell::new(false),
                started: Cell::new(false),
                finalized: Cell::new(false),
                state: RefCell::new(Some(state)),
                result: RefCell::default(),
            }))));
        }
        self.invoke(&mut state)
    }
}

fn bind_keywords(
    sig: &abi::Signature,
    kw: &Kw,
    vars: &V,
    f: &Function,
    original_name: &str,
    mut equals: impl FnMut(&V, &str) -> Py<bool>,
) -> Py<()> {
    let name = || {
        f.metadata
            .attr("__qualname__")
            .and_then(|v| v.text().map(str::to_owned))
            .unwrap_or_else(|| original_name.to_owned())
    };
    let rest = V::dict();
    for (k, v) in kw {
        let mut matches = |param: &str| match kw.original(k) {
            Some((_, key)) => equals(key, param),
            None => Ok(k == param),
        };
        let mut found = None;
        for param in sig.positional[sig.pos_only..]
            .iter()
            .chain(&sig.keyword_only)
        {
            if matches(param)? {
                found = Some(param);
                break;
            }
        }
        if let Some(param) = found {
            if vars.attr(param).is_some() {
                return Err(ty(format!(
                    "{}() got multiple values for argument '{param}'",
                    name()
                )));
            }
            vars.put(param, v.clone());
        } else if sig.kwarg.is_some() {
            kw.write(&rest, k, v);
        } else {
            let mut conflicts = Vec::new();
            for param in &sig.positional[..sig.pos_only] {
                for key in kw.keys() {
                    let same = match kw.original(key) {
                        Some((_, obj)) => equals(obj, param)?,
                        None => key == param,
                    };
                    if same {
                        conflicts.push(param.as_str());
                        break;
                    }
                }
            }
            if !conflicts.is_empty() {
                return Err(ty(format!(
                    "{}() got some positional-only arguments passed as keyword arguments: '{}'",
                    name(),
                    conflicts.join(", ")
                )));
            }
            return Err(ty(format!(
                "{}() got an unexpected keyword argument '{k}'",
                name()
            )));
        }
    }
    if let Some(n) = &sig.kwarg {
        vars.put(n, rest)
    }
    Ok(())
}
