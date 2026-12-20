use super::*;
use crate::project::absolute_import;

impl Lower<'_> {
    pub(super) fn stmt(&mut self, s: &Stmt) -> Result<()> {
        match s {
            Stmt::Pass(_) | Stmt::Global(_) | Stmt::Nonlocal(_) => {}
            Stmt::Expr(e) => {
                self.expr(&e.value)?;
            }
            Stmt::Assign(a) => {
                let value = self.expr(&a.value)?;
                for t in &a.targets {
                    self.store(t, value)?;
                }
            }
            Stmt::AnnAssign(a) => {
                self.check_annotation_scope(&a.annotation, "an annotation")?;
                if let Some(e) = &a.value {
                    let v = self.expr(e)?;
                    self.store(&a.target, v)?;
                } else {
                    // Without a value only evaluate the receiver and index.
                    // Neither an item access nor a descriptor should run.
                    match &*a.target {
                        Expr::Attribute(n) => {
                            self.expr(&n.value)?;
                        }
                        Expr::Subscript(n) => {
                            self.expr(&n.value)?;
                            self.expr(&n.slice)?;
                        }
                        _ => {}
                    }
                }
                if a.simple
                    && self.code.scope != Scope::Function
                    && let Expr::Name(name) = &*a.target
                {
                    let n = self.text(&abi::mangle(&self.private, name.id.as_str()));
                    let types = self.imm(abi::NONE);
                    let val = self.annotation(&a.annotation, types)?;
                    self.op(Op::Annotate, 0, &[n, val]);
                }
            }
            Stmt::AugAssign(a) => self.augment(a)?,
            Stmt::TypeAlias(a) => {
                let Expr::Name(name) = &*a.name else {
                    return Err(self.diagnostic(a, "E101", "expected a type alias name"));
                };
                let (params, _) = self.type_params(a.type_params.as_deref())?;
                self.check_annotation_scope(&a.value, "a type alias")?;
                let value = self.thunk(&a.value, params)?;
                let alias = self.sym(Op::TypeAlias, name.id.as_str(), &[value, params]);
                self.store(&a.name, alias)?;
            }
            Stmt::Delete(d) => {
                for x in &d.targets {
                    self.delete(x)?;
                }
            }
            Stmt::If(i) => {
                let done = self.new_block();
                for (test, body) in std::iter::once((Some(i.test.as_ref()), i.body.as_slice()))
                    .chain(
                        i.elif_else_clauses
                            .iter()
                            .map(|c| (c.test.as_ref(), c.body.as_slice())),
                    )
                {
                    let more = self.new_block();
                    if let Some(test) = test {
                        let r = self.expr(test)?;
                        let yes = self.new_block();
                        self.truth(r, yes, more);
                        self.start(yes);
                    }
                    self.suite(body)?;
                    self.go(done);
                    self.start(more);
                }
                self.go(done);
                self.start(done);
            }
            Stmt::While(w) => {
                let (top, body, otherwise, done) = (
                    self.new_block(),
                    self.new_block(),
                    self.new_block(),
                    self.new_block(),
                );
                self.go(top);
                self.start(top);
                self.trace_line();
                let r = self.expr(&w.test)?;
                self.truth(r, body, otherwise);
                self.start(body);
                self.loop_body(&w.body, top, done, None)?;
                self.start(otherwise);
                self.suite(&w.orelse)?;
                self.go(done);
                self.start(done);
            }
            Stmt::For(f) => {
                if f.is_async && !self.code.coroutine {
                    return Err(self.diagnostic(f, "E101", "async for outside async function"));
                }
                let source = self.expr(&f.iter)?;
                // Both iter() and next() errors point to the iterable
                // expression, even when it spans several physical lines.
                self.locate(f.iter.as_ref());
                let iter = self.op(
                    if f.is_async { Op::AsyncIter } else { Op::Iter },
                    0,
                    &[source],
                );
                let (top, body, otherwise, done) = (
                    self.new_block(),
                    self.new_block(),
                    self.new_block(),
                    self.new_block(),
                );
                self.go(top);
                self.start(top);
                self.locate(f);
                self.trace_line();
                self.locate(f.iter.as_ref());
                let v = self.next_value(iter, f.is_async, otherwise);
                self.end(Exit::Test(v, abi::END, otherwise, body));
                self.locate(f.target.as_ref());
                self.start(body);
                self.loop_body(&f.body, top, done, Some((iter, &f.target, v)))?;
                self.start(otherwise);
                self.suite(&f.orelse)?;
                self.go(done);
                self.start(done);
            }
            Stmt::Break(_) | Stmt::Continue(_) => {
                let Some(lp) = self.loops.last() else {
                    return Err(self.diagnostic(s, "E101", "break or continue outside loop"));
                };
                if self.in_star != lp.star_depth {
                    return Err(self.diagnostic(
                        s,
                        "E101",
                        "cannot leave except* block with break or continue",
                    ));
                }
                self.leave(
                    if matches!(s, Stmt::Break(_)) {
                        lp.done
                    } else {
                        lp.next
                    },
                    lp.depth,
                );
            }
            Stmt::Return(r) => {
                if self.code.scope != Scope::Function {
                    return Err(self.diagnostic(r, "E101", "return outside function"));
                }
                if self.in_star > 0 {
                    return Err(self.diagnostic(r, "E101", "cannot return from except*"));
                }
                if r.value.is_some() && self.code.coroutine && self.code.generator {
                    return Err(self.diagnostic(r, "E101", "return with value in async generator"));
                }
                if r.value.is_none() {
                    self.note_none();
                }
                let v = self.optional(r.value.as_deref())?;
                self.copy_to(self.return_value, v);
                self.leave(self.ret, 0);
            }
            Stmt::Assert(a) => {
                let r = self.expr(&a.test)?;
                let (ok, fail) = (self.new_block(), self.new_block());
                self.truth(r, ok, fail);
                self.start(fail);
                let msg = self.optional(a.msg.as_deref())?;
                self.throw_op(Op::Assertion, a.msg.is_some() as u32, &[msg]);
                self.start(ok);
            }
            Stmt::Raise(r) => {
                if let Some(exc) = &r.exc {
                    let ex = self.expr(exc)?;
                    let cause = self.optional(r.cause.as_deref())?;
                    self.throw_op(Op::Raise, r.cause.is_some() as u32, &[ex, cause]);
                } else {
                    self.throw_op(Op::Reraise, 0, &[])
                }
            }
            Stmt::Try(t) => {
                self.try_depth += 1;
                self.try_stmt(t)?;
                self.try_depth -= 1;
            }
            Stmt::With(w) => {
                if w.is_async && !self.code.coroutine {
                    return Err(self.diagnostic(w, "E101", "async with outside async function"));
                }
                self.with_items(&w.items, &w.body, w.is_async)?
            }
            Stmt::FunctionDef(f) => {
                let decorators = self.decorators(&f.decorator_list, &f.name)?;
                let line = f.decorator_list.first().map_or(self.line, |d| self.pos(d));
                let code = Code {
                    name: f.name.to_string(),
                    scope: Scope::Function,
                    line,
                    signature: sema::signature(Some(&f.parameters))
                        .map_err(|e| self.diagnostic(f, "E101", e))?,
                    coroutine: f.is_async,
                    doc: sema::docstring(&f.body),
                    ..Default::default()
                };
                let mut b = Bindings::for_code(&code, &self.private);
                b.visit_body(&f.body);
                let id = self
                    .child_with_params(code, b, f.type_params.as_deref(), |s| s.suite(&f.body))?;
                let (params, _) = self.type_params(f.type_params.as_deref())?;
                let v = self.function(id, Some(&f.parameters), f.returns.as_deref(), params)?;
                self.decorate(v, f.name.as_str(), decorators);
            }
            Stmt::ClassDef(c) => {
                let decorators = self.decorators(&c.decorator_list, &c.name)?;
                // The header sees the surrounding private names. Only the
                // declared parameters get new bindings in the class scope.
                let (mut params, names) = self.type_params(c.type_params.as_deref())?;
                let outer = std::mem::replace(&mut self.type_names, names);
                self.header_types = c.type_params.as_ref().map(|_| params);
                if self.header_types.is_some()
                    && let Some(args) = c.arguments.as_deref()
                {
                    for arg in &args.args {
                        self.check_annotation_scope(arg, "a generic class definition")?;
                    }
                    for kw in &args.keywords {
                        self.check_annotation_scope(&kw.value, "a generic class definition")?;
                    }
                }
                let (args, kw) = self.arguments(c.arguments.as_deref())?;
                self.header_types = None;
                let names = std::mem::replace(&mut self.type_names, outer);
                if let Some(ts) = c.type_params.as_deref()
                    && names
                        .keys()
                        .any(|n| abi::mangle(&self.private, n) != abi::mangle(&c.name, n))
                {
                    params = self.op(Op::Dict, 0, &[]);
                    for p in ts {
                        let name = p.name().as_str();
                        let id = self.text(&abi::mangle(&c.name, name));
                        self.op(Op::Put, 0, &[params, id, names[name]]);
                    }
                }
                let line = c
                    .decorator_list
                    .first()
                    .map_or_else(|| self.pos(c), |d| self.pos(d));
                let code = Code {
                    name: c.name.to_string(),
                    scope: Scope::Class,
                    line,
                    doc: sema::docstring(&c.body),
                    class_body: Some(sema::class_body(c, self.string_annotations())),
                    ..Default::default()
                };
                let mut b = Bindings::for_code(&code, &self.private);
                b.visit_body(&c.body);
                let id = self
                    .child_with_params(code, b, c.type_params.as_deref(), |s| s.suite(&c.body))?;
                let cls = self.op(Op::Class, id, &[args, kw, params]);
                self.decorate(cls, c.name.as_str(), decorators);
            }
            Stmt::Import(imp) => {
                if imp.is_lazy {
                    self.validate_lazy(imp)?;
                }
                for a in &imp.names {
                    let name = a.name.as_str();
                    let root = name.split('.').next().unwrap();
                    let module = self.import_stmt(name, 0, None, imp.is_lazy, a.asname.is_some());
                    self.sym(
                        Op::Store,
                        a.asname.as_ref().map_or(root, |v| v.as_str()),
                        &[module],
                    );
                }
            }
            Stmt::ImportFrom(imp) => {
                let import = absolute_import(self.src, imp)?;
                if imp.is_lazy {
                    self.validate_lazy(imp)?;
                }
                if import == "__future__" {
                    if imp.is_lazy || imp.end().to_usize() > self.src.future_end {
                        return Err(self.diagnostic(
                            imp,
                            "E101",
                            "future imports must be eager and at the beginning of the file",
                        ));
                    }
                    for alias in &imp.names {
                        match alias.name.as_str() {
                            "nested_scopes" | "generators" | "division" | "absolute_import"
                            | "with_statement" | "print_function" | "unicode_literals"
                            | "generator_stop" | "annotations" | "barry_as_FLUFL" => {}
                            n => {
                                return Err(self.diagnostic(
                                    alias,
                                    "E101",
                                    format!("future feature {n} is not defined"),
                                ));
                            }
                        }
                    }
                }
                let members = imp
                    .names
                    .iter()
                    .map(|x| x.name.as_str())
                    .collect::<Vec<_>>();
                let raw = imp.module.as_ref().map_or("", |m| m.as_str());
                let module = self.import_stmt(raw, imp.level, Some(&members), imp.is_lazy, false);
                for a in &imp.names {
                    if a.name.as_str() == "*" {
                        if self.code.scope != Scope::Module || imp.is_lazy {
                            return Err(self.diagnostic(imp, "E101", "invalid import *"));
                        }
                        self.op(Op::ImportAll, 0, &[module]);
                    } else {
                        let v = self.sym(Op::ImportFrom, a.name.as_str(), &[module]);
                        self.sym(
                            Op::Store,
                            a.asname.as_ref().unwrap_or(&a.name).as_str(),
                            &[v],
                        );
                    }
                }
            }
            Stmt::Match(m) => self.match_stmt(m)?,
            Stmt::IpyEscapeCommand(_) => {
                return Err(self.diagnostic(s, "E301", "IPython syntax is not supported"));
            }
        }
        Ok(())
    }
    fn import_stmt(
        &mut self,
        name: &str,
        level: u32,
        members: Option<&[&str]>,
        lazy: bool,
        alias: bool,
    ) -> Reg {
        let mut flags = 0;
        if self.code.scope == Scope::Module
            && self.try_depth == 0
            && name != "__future__"
            && members != Some(&["*"][..])
        {
            flags |= abi::imports::ELIGIBLE;
        }
        if lazy {
            flags |= abi::imports::LAZY;
        }
        if alias {
            flags |= abi::imports::ALIASED;
        }
        let id = self.unit.name(name);
        self.references.push((Op::Import, id));
        let module = self.text(name);
        let from = if let Some(names) = members {
            let items = names
                .iter()
                .map(|s| self.unit.literal(Literal::Text((*s).into())))
                .collect();
            self.ct(Literal::Tuple(items))
        } else {
            self.imm(abi::NONE)
        };
        let depth = self.ct(Literal::Int(level.to_string()));
        self.op(Op::Import, flags, &[module, from, depth])
    }
    fn validate_lazy(&self, node: &impl Ranged) -> Result<()> {
        if self.code.scope != Scope::Module || self.try_depth > 0 {
            return Err(self.diagnostic(
                node,
                "E101",
                "lazy import requires module scope outside try statements",
            ));
        }
        Ok(())
    }
    fn loop_body(
        &mut self,
        body: &[Stmt],
        next: Label,
        done: Label,
        assignment: Option<(Reg, &Expr, Reg)>,
    ) -> Result<()> {
        self.loops.push(LoopTarget {
            star_depth: self.in_star,
            done,
            next,
            depth: self.cleanup.len(),
            iterator: assignment.map(|a| a.0),
        });
        if let Some((_, target, value)) = assignment {
            self.store(target, value)?;
        }
        self.suite(body)?;
        if self.open()
            && let Some(first) = self.blocks[next].body.first()
        {
            let head = first.position;
            self.op(Op::TraceLine, 2 + head, &[]);
        }
        self.go(next);
        self.loops.pop();
        Ok(())
    }
    fn decorators(
        &mut self,
        d: &[ast::Decorator],
        name: &ast::Identifier,
    ) -> Result<Vec<(Reg, u32)>> {
        let mut out = Vec::new();
        for (index, decorator) in d.iter().enumerate() {
            self.locate(decorator);
            if index != 0 {
                self.trace_line();
            }
            out.push((self.expr(&decorator.expression)?, self.position));
        }
        if !d.is_empty() {
            self.locate(name);
            self.trace_line();
        }
        Ok(out)
    }
    fn decorate(&mut self, mut r: Reg, name: &str, decs: Vec<(Reg, u32)>) {
        let header = (self.line, self.position);
        for (d, site) in decs.into_iter().rev() {
            self.position = site;
            self.line = self.code.positions[site as usize][0];
            self.trace_line();
            r = self.op(Op::Call1, 0, &[d, r]);
        }
        if self.position != header.1 {
            (self.line, self.position) = header;
            self.trace_line();
        }
        self.sym(Op::Store, name, &[r]);
    }
    pub(super) fn store(&mut self, t: &Expr, v: Reg) -> Result<()> {
        match t {
            Expr::Name(n) => {
                self.sym(Op::Store, n.id.as_str(), &[v]);
            }
            Expr::Attribute(a) => {
                let obj = self.expr(&a.value)?;
                self.sym(Op::SetAttr, a.attr.as_str(), &[obj, v]);
            }
            Expr::Subscript(a) => {
                let obj = self.expr(&a.value)?;
                let index = self.expr(&a.slice)?;
                self.op(Op::SetItem, 0, &[obj, index, v]);
            }
            Expr::Tuple(a) => self.unpack(&a.elts, v)?,
            Expr::List(a) => self.unpack(&a.elts, v)?,
            _ => return Err(self.diagnostic(t, "E101", "invalid assignment target")),
        }
        Ok(())
    }
    fn unpack(&mut self, targets: &[Expr], value: Reg) -> Result<()> {
        let stars = targets
            .iter()
            .enumerate()
            .filter(|(_, v)| matches!(v, Expr::Starred(_)))
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if stars.len() > 1 || targets.len() > 65535 {
            bail!("invalid sequence assignment")
        }
        let k = match stars.first() {
            Some(&i) => i as u32 | (((targets.len() - i) as u32) << 16),
            None => targets.len() as u32,
        };
        let vs = self.op(Op::Unpack, k, &[value]);
        for (i, t) in targets.iter().enumerate() {
            let v = self.op(Op::ItemAt, i as u32, &[vs]);
            self.store(
                if let Expr::Starred(x) = t {
                    &x.value
                } else {
                    t
                },
                v,
            )?;
        }
        Ok(())
    }
    fn augment(&mut self, a: &ast::StmtAugAssign) -> Result<()> {
        enum Place<'s> {
            Name(&'s str),
            Attr(Reg, &'s str),
            Index(Reg, Reg),
        }
        let (loc, left) = match &*a.target {
            Expr::Name(n) => (
                Place::Name(n.id.as_str()),
                self.sym(Op::Load, n.id.as_str(), &[]),
            ),
            Expr::Attribute(t) => {
                let obj = self.expr(&t.value)?;
                (
                    Place::Attr(obj, t.attr.as_str()),
                    self.sym(Op::GetAttr, t.attr.as_str(), &[obj]),
                )
            }
            Expr::Subscript(t) => {
                let obj = self.expr(&t.value)?;
                let idx = self.expr(&t.slice)?;
                (Place::Index(obj, idx), self.op(Op::GetItem, 0, &[obj, idx]))
            }
            _ => return Err(self.diagnostic(a, "E101", "invalid augmented assignment")),
        };
        let right = self.expr(&a.value)?;
        let v = self.sym(Op::Inplace, a.op.as_str(), &[left, right]);
        match loc {
            Place::Name(n) => self.sym(Op::Store, n, &[v]),
            Place::Attr(obj, n) => self.sym(Op::SetAttr, n, &[obj, v]),
            Place::Index(obj, index) => self.op(Op::SetItem, 0, &[obj, index, v]),
        };
        Ok(())
    }
    fn delete(&mut self, t: &Expr) -> Result<()> {
        match t {
            Expr::Name(n) => {
                self.sym(Op::Delete, n.id.as_str(), &[]);
            }
            Expr::Subscript(a) => {
                let obj = self.expr(&a.value)?;
                let index = self.expr(&a.slice)?;
                self.op(Op::DelItem, 0, &[obj, index]);
            }
            Expr::Attribute(a) => {
                let obj = self.expr(&a.value)?;
                self.sym(Op::DelAttr, a.attr.as_str(), &[obj]);
            }
            Expr::List(a) => {
                for elem in &a.elts {
                    self.delete(elem)?;
                }
            }
            Expr::Tuple(a) => {
                for elem in &a.elts {
                    self.delete(elem)?;
                }
            }
            _ => return Err(self.diagnostic(t, "E101", "invalid delete target")),
        }
        Ok(())
    }
}
