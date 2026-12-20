use super::*;
use ast::{Arguments, BoolOp, Comprehension, InterpolatedStringElement as Part, Number};

#[derive(Clone, Copy)]
enum Collect<'a> {
    List(&'a Expr),
    Set(&'a Expr),
    Dict(Option<&'a Expr>, &'a Expr),
    Yield(&'a Expr),
}

impl Collect<'_> {
    fn suspends(self, gens: &[Comprehension]) -> bool {
        use ast::visitor;
        struct Suspension(bool);
        impl<'a> Visitor<'a> for Suspension {
            fn visit_expr(&mut self, expr: &'a Expr) {
                if self.0 {
                    return;
                }
                match expr {
                    Expr::Await(_) => self.0 = true,
                    // A nested generator evaluates only its first iterable
                    // here. Its body suspends in its own continuation.
                    Expr::Generator(g) => {
                        if let Some(first) = g.generators.first() {
                            self.visit_expr(&first.iter);
                        }
                    }
                    Expr::Lambda(l) => {
                        if let Some(args) = &l.parameters {
                            for param in args.iter_non_variadic_params() {
                                if let Some(default) = param.default() {
                                    self.visit_expr(default);
                                }
                            }
                        }
                    }
                    _ => visitor::walk_expr(self, expr),
                }
            }
            fn visit_comprehension(&mut self, clause: &'a Comprehension) {
                self.0 |= clause.is_async;
                visitor::walk_comprehension(self, clause);
            }
        }
        let mut probe = Suspension(false);
        for (index, part) in gens.iter().enumerate() {
            if part.is_async {
                return true;
            }
            if index > 0 {
                probe.visit_expr(&part.iter);
            }
            probe.visit_expr(&part.target);
            for cond in &part.ifs {
                probe.visit_expr(cond);
            }
        }
        match self {
            Self::Dict(key, value) => {
                if let Some(k) = key {
                    probe.visit_expr(k);
                }
                probe.visit_expr(value);
            }
            Self::List(e) | Self::Set(e) | Self::Yield(e) => probe.visit_expr(e),
        }
        probe.0
    }
}

impl Lower<'_> {
    pub(super) fn optional(&mut self, e: Option<&Expr>) -> Result<Reg> {
        match e {
            Some(x) => self.expr(x),
            None => Ok(self.imm(abi::NONE)),
        }
    }
    pub(super) fn expr(&mut self, e: &Expr) -> Result<Reg> {
        let prev = (self.line, self.position);
        self.locate(e);
        if Self::immutable_literal(e) {
            let id = self.constant_index(e)?;
            self.note_literal(id);
        }
        let result = self.expression(e)?;
        (self.line, self.position) = prev;
        Ok(result)
    }
    fn expression(&mut self, e: &Expr) -> Result<Reg> {
        Ok(match e {
            Expr::NoneLiteral(_) => self.imm(abi::NONE),
            Expr::EllipsisLiteral(_) => self.imm(abi::ELLIPSIS),
            Expr::BooleanLiteral(b) => self.imm(if b.value { abi::TRUE } else { abi::FALSE }),
            Expr::NumberLiteral(n) => match &n.value {
                Number::Int(v) => match v.as_i64().and_then(abi::tag_int) {
                    Some(tag) => self.imm(tag),
                    None => self.ct(self.number_literal(n, false)?),
                },
                _ => self.ct(self.number_literal(n, false)?),
            },
            Expr::StringLiteral(s) => self.text(s.value.to_str()),
            Expr::BytesLiteral(s) => self.ct(Literal::Bytes(s.value.bytes().collect())),
            Expr::Name(n) => {
                if let Some(&r) = self.type_names.get(n.id.as_str()) {
                    self.op(Op::Copy, 0, &[r])
                } else {
                    self.sym(Op::Load, n.id.as_str(), &[])
                }
            }
            Expr::Named(n) => {
                let r = self.expr(&n.value)?;
                if let Expr::Name(name) = &*n.target
                    && self.code.scope == Scope::Comprehension
                {
                    self.sym(Op::OuterStore, name.id.as_str(), &[r]);
                } else {
                    self.store(&n.target, r)?;
                }
                r
            }
            Expr::BinOp(b) => {
                let l = self.expr(&b.left)?;
                let r = self.expr(&b.right)?;
                self.sym(Op::Binary, b.op.as_str(), &[l, r])
            }
            Expr::UnaryOp(u) => {
                let r = self.expr(&u.operand)?;
                self.sym(Op::Unary, u.op.as_str(), &[r])
            }
            Expr::BoolOp(b) => {
                let out = self.reg();
                let end = self.new_block();
                for (i, v) in b.values.iter().enumerate() {
                    let r = self.expr(v)?;
                    self.copy_to(out, r);
                    if i + 1 == b.values.len() {
                        self.go(end);
                    } else {
                        let next = self.new_block();
                        if b.op == BoolOp::And {
                            self.truth(r, next, end)
                        } else {
                            self.truth(r, end, next)
                        }
                        self.start(next);
                    }
                }
                self.start(end);
                out
            }
            Expr::Compare(c) => {
                let out = self.reg();
                let end = self.new_block();
                let mut left = self.expr(&c.operands[0])?;
                for (i, op) in c.ops.iter().enumerate() {
                    let right = self.expr(&c.operands[i + 1])?;
                    let v = self.sym(Op::Compare, op.as_str(), &[left, right]);
                    self.copy_to(out, v);
                    if i + 1 < c.ops.len() {
                        let next = self.new_block();
                        self.truth(v, next, end);
                        self.start(next);
                    }
                    left = right;
                }
                self.go(end);
                self.start(end);
                out
            }
            Expr::If(x) => {
                let cond = self.expr(&x.test)?;
                let yes = self.new_block();
                let no = self.new_block();
                let end = self.new_block();
                let dst = self.reg();
                self.truth(cond, yes, no);
                for (block, expr) in [(yes, &x.body), (no, &x.orelse)] {
                    self.start(block);
                    let v = self.expr(expr)?;
                    self.copy_to(dst, v);
                    self.go(end);
                }
                self.start(end);
                dst
            }
            Expr::Attribute(a) => {
                let obj = self.expr(&a.value)?;
                self.sym(Op::GetAttr, a.attr.as_str(), &[obj])
            }
            Expr::Subscript(a) => {
                let obj = self.expr(&a.value)?;
                let key = self.expr(&a.slice)?;
                self.op(Op::GetItem, 0, &[obj, key])
            }
            Expr::Slice(s) => {
                let a = self.optional(s.lower.as_deref())?;
                let b = self.optional(s.upper.as_deref())?;
                let c = self.optional(s.step.as_deref())?;
                self.op(Op::Slice, 0, &[a, b, c])
            }
            Expr::Tuple(x) if x.elts.iter().all(Self::immutable_literal) => {
                self.constant_sequence(&x.elts)?
            }
            Expr::List(x) if x.elts.len() >= 3 && x.elts.iter().all(Self::immutable_literal) => {
                let data = self.constant_sequence(&x.elts)?;
                self.op(Op::ListFromTuple, 0, &[data])
            }
            Expr::Set(x) if x.elts.len() >= 3 && x.elts.iter().all(Self::immutable_literal) => {
                let data = self.constant_sequence(&x.elts)?;
                self.op(Op::Set, 0, &[data])
            }
            Expr::Dict(d)
                if d.items.len() >= 3
                    && d.items.iter().all(|item| {
                        item.key.as_ref().is_some_and(Self::immutable_literal)
                            && Self::immutable_literal(&item.value)
                    }) =>
            {
                let mut entries = Vec::with_capacity(d.items.len() * 2);
                for item in &d.items {
                    entries.push(self.constant_index(item.key.as_ref().unwrap())?);
                    entries.push(self.constant_index(&item.value)?);
                }
                let data = self.ct(Literal::Tuple(entries));
                self.op(Op::DictFromPairs, 0, &[data])
            }
            Expr::List(x) => self.sequence(&x.elts)?,
            Expr::Tuple(x) => {
                let r = self.sequence(&x.elts)?;
                self.op(Op::Tuple, 0, &[r])
            }
            Expr::Set(x) => {
                let r = self.sequence(&x.elts)?;
                self.op(Op::Set, 0, &[r])
            }
            Expr::Dict(d) => {
                let map = self.op(Op::Dict, 0, &[]);
                for item in &d.items {
                    if let Some(k) = &item.key {
                        let key = self.expr(k)?;
                        let val = self.expr(&item.value)?;
                        self.op(Op::Put, 0, &[map, key, val]);
                    } else {
                        let val = self.expr(&item.value)?;
                        self.op(Op::Update, 0, &[map, val]);
                    }
                }
                map
            }
            Expr::Call(c) => {
                if let Expr::Name(n) = &*c.func {
                    let name = n.id.as_str();
                    if self.dynamic_builtin(name) {
                        if self.unit.defer_dynamic_code {
                            let message=self.diagnostic(e,"W301",format!("execution of builtin '{name}' remains unsupported and stops the program with R301"));
                            self.unit.warnings.insert(message.to_string());
                        } else {
                            self.unit
                                .blocked
                                .record(self.src, e.start().to_usize(), name);
                        }
                    }
                }
                if c.arguments.keywords.is_empty()
                    && c.arguments.args.len() <= 2
                    && !c
                        .arguments
                        .args
                        .iter()
                        .any(|a| matches!(a, Expr::Starred(_)))
                {
                    // Bind before evaluating arguments, even when they suspend
                    // or replace the method. Both slots participate in unwinding.
                    let (mut args, ops) = if let Expr::Attribute(attr) = &*c.func {
                        let prev = (self.line, self.position);
                        self.locate(attr);
                        let obj = self.expr(&attr.value)?;
                        let receiver = self.imm(abi::NONE);
                        let func = self.sym(Op::GetMethod, attr.attr.as_str(), &[obj, receiver]);
                        (self.line, self.position) = prev;
                        (
                            vec![func, receiver],
                            [Op::Method0, Op::Method1, Op::Method2],
                        )
                    } else {
                        (vec![self.expr(&c.func)?], [Op::Call0, Op::Call1, Op::Call2])
                    };
                    for a in &c.arguments.args {
                        args.push(self.call_argument(a)?);
                    }
                    self.call_site(&c.arguments);
                    self.op(ops[c.arguments.args.len()], 0, &args)
                } else {
                    let f = self.expr(&c.func)?;
                    let (args, kw) = self.arguments(Some(&c.arguments))?;
                    self.call_site(&c.arguments);
                    let expanded = c
                        .arguments
                        .args
                        .iter()
                        .any(|a| matches!(a, Expr::Starred(_)))
                        || c.arguments.keywords.iter().any(|kw| kw.arg.is_none());
                    self.op(Op::Call, u32::from(expanded), &[f, args, kw])
                }
            }
            Expr::Lambda(l) => {
                let p = l.parameters.as_deref();
                let code = Code {
                    name: "<lambda>".into(),
                    scope: Scope::Function,
                    signature: sema::signature(p).map_err(|e| self.diagnostic(l, "E101", e))?,
                    line: self.line,
                    ..Default::default()
                };
                let mut b = Bindings::for_code(&code, &self.private);
                b.visit_expr(&l.body);
                let id = self.child(code, b, |s| {
                    let v = s.expr(&l.body)?;
                    s.end(Exit::Return(v));
                    Ok(())
                })?;
                let types = self.header_types.unwrap_or_else(|| self.imm(abi::NONE));
                self.function(id, p, None, types)?
            }
            Expr::FString(f) => {
                let parts = self.op(Op::List, 0, &[]);
                for part in f.value.iter() {
                    match part {
                        ast::FStringPartRef::Literal(l) => {
                            let x = self.text(&l.value);
                            self.op(Op::Append, 0, &[parts, x]);
                        }
                        ast::FStringPartRef::FString(s) => {
                            self.format_parts(parts, &s.elements, false)?
                        }
                    }
                }
                self.op(Op::Join, 0, &[parts])
            }
            Expr::TString(t) => {
                let parts = self.op(Op::List, 0, &[]);
                for ts in t.value.iter() {
                    self.format_parts(parts, &ts.elements, true)?;
                }
                let empty = self.imm(abi::NONE);
                self.op(Op::Template, 0, &[parts, empty])
            }
            Expr::ListComp(c) => self.comprehension(e, &c.generators, Collect::List(&c.elt))?,
            Expr::SetComp(c) => self.comprehension(e, &c.generators, Collect::Set(&c.elt))?,
            Expr::DictComp(c) => {
                self.comprehension(e, &c.generators, Collect::Dict(c.key.as_deref(), &c.value))?
            }
            Expr::Generator(c) => self.comprehension(e, &c.generators, Collect::Yield(&c.elt))?,
            Expr::Yield(y) => {
                if self.code.scope != Scope::Function {
                    return Err(self.diagnostic(y, "E101", "yield outside function"));
                }
                let v = self.optional(y.value.as_deref())?;
                let v = if self.code.coroutine {
                    self.op(Op::AsyncYield, 0, &[v])
                } else {
                    v
                };
                self.suspend(v);
                self.op(Op::Resume, 0, &[])
            }
            Expr::YieldFrom(y) => {
                if self.code.scope != Scope::Function || self.code.coroutine {
                    return Err(self.diagnostic(
                        y,
                        "E101",
                        "yield from outside synchronous function",
                    ));
                }
                let v = self.expr(&y.value)?;
                self.yield_from(v, false)
            }
            Expr::Await(a) => {
                if !self.code.coroutine {
                    return Err(self.diagnostic(a, "E101", "await outside async function"));
                }
                let v = self.expr(&a.value)?;
                self.yield_from(v, true)
            }
            Expr::Starred(_) => {
                return Err(self.diagnostic(e, "E101", "invalid starred expression"));
            }
            Expr::IpyEscapeCommand(_) => {
                return Err(self.diagnostic(e, "E301", "IPython commands are not Python source"));
            }
        })
    }
    fn format_parts(&mut self, parts: Reg, items: &[Part], template: bool) -> Result<()> {
        for element in items {
            let value = match element {
                Part::Literal(t) => self.text(&t.value),
                Part::Interpolation(x) => {
                    if x.debug_text.is_some() {
                        let v = self.text(&self.src.interpolation(
                            x.start().to_usize() + 1,
                            x.expression.end().to_usize(),
                            x.end().to_usize(),
                            true,
                        ));
                        self.op(Op::Append, 0, &[parts, v]);
                    }
                    let r = self.expr(&x.expression)?;
                    let spec = if let Some(f) = &x.format_spec {
                        let sub = self.op(Op::List, 0, &[]);
                        self.format_parts(sub, &f.elements, false)?;
                        self.op(Op::Join, 0, &[sub])
                    } else {
                        self.text("")
                    };
                    let conversion = x.conversion.to_byte().unwrap_or(
                        if x.debug_text.is_some() && x.format_spec.is_none() {
                            b'r'
                        } else {
                            0
                        },
                    ) as u32;
                    if template {
                        // The interpolation records the original expression, including
                        // surrounding whitespace and grouping parentheses.
                        let start = x.start().to_usize() + 1;
                        let end = x.expression.end().to_usize();
                        let text = self.text(&self.src.interpolation(
                            start,
                            end,
                            x.end().to_usize(),
                            false,
                        ));
                        self.op(Op::Interpolation, conversion, &[r, spec, text])
                    } else {
                        self.op(Op::Format, conversion, &[r, spec])
                    }
                }
            };
            self.op(Op::Append, 0, &[parts, value]);
        }
        Ok(())
    }
    fn call_argument(&mut self, arg: &Expr) -> Result<Reg> {
        let parent = (self.line, self.position);
        self.locate(arg);
        if self.line != parent.0 {
            self.op(Op::TraceLine, 1, &[]);
        }
        let value = self.expr(arg);
        (self.line, self.position) = parent;
        value
    }
    fn call_site(&mut self, args: &Arguments) {
        // Report the transfer back from a multiline argument list to the
        // call. Keep the enclosing statement for traceback attribution.
        let last = args
            .keywords
            .last()
            .map(|k| &k.value)
            .or_else(|| args.args.last());
        if last.is_some_and(|expr| self.pos(expr) != self.line) {
            self.op(Op::TraceLine, 1, &[]);
        }
    }
    fn sequence(&mut self, elems: &[Expr]) -> Result<Reg> {
        self.collect_arguments(elems, false)
    }
    fn collect_arguments(&mut self, elems: &[Expr], call: bool) -> Result<Reg> {
        let v = self.op(Op::List, 0, &[]);
        for arg in elems {
            let (value, op) = if let Expr::Starred(s) = arg {
                (&*s.value, Op::Extend)
            } else {
                (arg, Op::Append)
            };
            let item = if call {
                self.call_argument(value)?
            } else {
                self.expr(value)?
            };
            self.op(op, 0, &[v, item]);
        }
        Ok(v)
    }
    pub(super) fn arguments(&mut self, a: Option<&Arguments>) -> Result<(Reg, Reg)> {
        let list = if let Some(args) = a {
            self.collect_arguments(&args.args, true)?
        } else {
            self.op(Op::List, 0, &[])
        };
        let kw = self.op(Op::Dict, 0, &[]);
        let mut seen = BTreeSet::new();
        if let Some(args) = a {
            for item in &args.keywords {
                let v = self.call_argument(&item.value)?;
                if let Some(name) = &item.arg {
                    if !seen.insert(name.as_str()) {
                        return Err(self.diagnostic(name, "E101", "keyword argument repeated"));
                    }
                    self.sym(Op::Keyword, name.as_str(), &[kw, v]);
                } else {
                    self.op(Op::Keywords, 0, &[kw, v]);
                }
            }
        }
        Ok((list, kw))
    }
    fn comprehension(
        &mut self,
        outer: &Expr,
        gens: &[Comprehension],
        collect: Collect<'_>,
    ) -> Result<Reg> {
        let first = gens.first().context("empty comprehension")?;
        let it = self.expr(&first.iter)?;
        let outer_location = (self.line, self.position);
        self.locate(&first.iter);
        let iter = self.op(
            if first.is_async {
                Op::AsyncIter
            } else {
                Op::Iter
            },
            0,
            &[it],
        );
        (self.line, self.position) = outer_location;
        let name = match collect {
            Collect::List(_) => "<listcomp>",
            Collect::Dict(..) => "<dictcomp>",
            Collect::Set(_) => "<setcomp>",
            Collect::Yield(_) => "<genexpr>",
        };
        let code = Code {
            name: name.into(),
            scope: Scope::Comprehension,
            line: self.line,
            signature: Signature {
                positional: vec![".0".into()],
                ..Default::default()
            },
            generator: matches!(collect, Collect::Yield(_)),
            coroutine: collect.suspends(gens),
            ..Default::default()
        };
        let is_coro = code.coroutine && !code.generator;
        if is_coro && !self.code.coroutine {
            return Err(self.diagnostic(
                outer,
                "E101",
                "asynchronous comprehension outside of an asynchronous function",
            ));
        }
        let mut bindings = Bindings::for_code(&code, &self.private);
        for g in gens {
            bindings.visit_expr(&g.target);
        }
        let id = self.child(code, bindings, |s| {
            let dst = match collect {
                Collect::List(_) => s.op(Op::List, 0, &[]),
                Collect::Set(_) => {
                    let l = s.op(Op::List, 0, &[]);
                    s.op(Op::Set, 0, &[l])
                }
                Collect::Dict(..) => s.op(Op::Dict, 0, &[]),
                Collect::Yield(_) => s.imm(abi::NONE),
            };
            let itr = s.sym(Op::Load, ".0", &[]);
            s.comp_loop(itr, gens, collect, dst)?;
            s.end(Exit::Return(dst));
            Ok(())
        })?;
        if !self.unit.program.functions[id as usize].generator {
            // Native helpers implement inlined comprehensions. Their error
            // sites must be addressable on the enclosing Python code object.
            let child = &mut self.unit.program.functions[id as usize];
            let base = self.code.positions.len() as u32;
            child.inline_base = Some(base);
            self.code.positions.extend_from_slice(&child.positions);
            self.code.edges.extend(
                child
                    .edges
                    .iter()
                    .map(|&[from, kind, to]| [from + base, kind, to + base]),
            );
        }
        let types = self.header_types.unwrap_or_else(|| self.imm(abi::NONE));
        let v = self.op(Op::Comprehension, id, &[it, iter, types]);
        Ok(if is_coro { self.yield_from(v, true) } else { v })
    }
    fn comp_loop(
        &mut self,
        it: Reg,
        gens: &[Comprehension],
        collect: Collect<'_>,
        dst: Reg,
    ) -> Result<()> {
        let g = &gens[0];
        let top = self.new_block();
        let body = self.new_block();
        let end = self.new_block();
        self.go(top);
        self.start(top);
        self.locate(&g.iter);
        let v = self.next_value(it, g.is_async, end);
        self.end(Exit::Test(v, abi::END, end, body));
        self.start(body);
        self.store(&g.target, v)?;
        for cond in &g.ifs {
            let r = self.expr(cond)?;
            let next = self.new_block();
            self.truth(r, next, top);
            self.start(next);
        }
        if let Some(n) = gens.get(1) {
            let x = self.expr(&n.iter)?;
            self.locate(&n.iter);
            let iter = self.op(if n.is_async { Op::AsyncIter } else { Op::Iter }, 0, &[x]);
            self.comp_loop(iter, &gens[1..], collect, dst)?;
        } else {
            match collect {
                Collect::List(e) | Collect::Set(e) => {
                    let spread = matches!(e, Expr::Starred(_));
                    let v = self.expr(if let Expr::Starred(x) = e {
                        &x.value
                    } else {
                        e
                    })?;
                    let op = match (collect, spread) {
                        (Collect::List(_), true) => Op::Extend,
                        (Collect::List(_), false) => Op::Append,
                        (_, true) => Op::Update,
                        _ => Op::AddSet,
                    };
                    self.op(op, 0, &[dst, v]);
                }
                Collect::Dict(k, e) => {
                    if let Some(key) = k {
                        let a = self.expr(key)?;
                        let b = self.expr(e)?;
                        self.op(Op::Put, 0, &[dst, a, b]);
                    } else {
                        let b = self.expr(e)?;
                        self.op(Op::Update, 0, &[dst, b]);
                    }
                }
                Collect::Yield(e) => {
                    if let Expr::Starred(spread) = e {
                        let source = self.expr(&spread.value)?;
                        let it = self.op(Op::Iter, 0, &[source]);
                        let top = self.new_block();
                        let body = self.new_block();
                        let done = self.new_block();
                        self.go(top);
                        self.start(top);
                        let x = self.op(Op::Next, 0, &[it]);
                        self.end(Exit::Test(x, abi::END, done, body));
                        self.start(body);
                        let x = if self.code.coroutine {
                            self.op(Op::AsyncYield, 0, &[x])
                        } else {
                            x
                        };
                        self.suspend(x);
                        self.op(Op::Resume, 0, &[]);
                        self.go(top);
                        self.start(done);
                    } else {
                        let x = self.expr(e)?;
                        let x = if self.code.coroutine {
                            self.op(Op::AsyncYield, 0, &[x])
                        } else {
                            x
                        };
                        self.suspend(x);
                        self.op(Op::Resume, 0, &[]);
                    }
                }
            }
        }
        if !self.code.generator {
            self.locate(&g.iter);
            self.op(Op::TraceLine, 1, &[]);
        }
        self.go(top);
        self.start(end);
        Ok(())
    }
}
