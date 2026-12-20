use super::*;

impl Lower<'_> {
    // A return, break or continue can cross several protected regions. Route
    // the transfer through a single copy of each cleanup in inside-out order.
    pub(super) fn leave(&mut self, target: Label, depth: usize) {
        if !self.open() {
            return;
        }
        if self.cleanup.len() <= depth {
            self.go(target);
            return;
        }
        let c = self.cleanup.last_mut().unwrap();
        let index = c
            .targets
            .iter()
            .position(|t| *t == (target, depth))
            .unwrap_or_else(|| {
                c.targets.push((target, depth));
                c.targets.len() - 1
            });
        let (gate, why, exception) = (c.gate, c.why, c.exception);
        self.assign(why, Rhs::Immediate(abi::tag_int(index as i64).unwrap()));
        self.assign(exception, Rhs::Immediate(abi::NONE));
        self.go(gate);
    }
    fn protected(
        &mut self,
        handled: bool,
        body: impl FnOnce(&mut Self) -> Result<()>,
        cleanup: impl FnOnce(&mut Self, Reg) -> Result<Reg>,
    ) -> Result<()> {
        let (prev, handler, gate, done) = (
            self.fail,
            self.new_block(),
            self.new_block(),
            self.new_block(),
        );
        let why = self.reg();
        let exception = self.reg();
        let depth = self.cleanup.len();
        self.cleanup.push(Cleanup {
            gate,
            why,
            exception,
            targets: vec![(done, depth)],
        });
        self.fail = handler;
        body(self)?;
        self.leave(done, depth);
        self.fail = prev;
        let c = self.cleanup.pop().unwrap();
        self.start(handler);
        self.assign(exception, Rhs::Call(Op::TakeError, 0, vec![]));
        self.assign(why, Rhs::Immediate(abi::tag_int(0).unwrap()));
        self.go(gate);
        self.start(gate);
        let pending = cleanup(self, exception)?;
        let route = self.new_block();
        let raise = self.new_block();
        self.end(Exit::Test(pending, abi::NONE, route, raise));
        self.start(raise);
        self.throw_op(Op::Restore, handled as u32, &[pending]);
        self.start(route);
        for (i, &(target, level)) in c.targets.iter().enumerate().skip(1) {
            let hit = self.new_block();
            let next = self.new_block();
            self.end(Exit::Test(why, abi::tag_int(i as i64).unwrap(), hit, next));
            self.start(hit);
            self.leave(target, level);
            self.start(next);
        }
        self.go(done);
        self.start(done);
        Ok(())
    }
    pub(super) fn throw_op(&mut self, op: Op, imm: u32, args: &[Reg]) {
        self.op(op, imm, args);
        self.end(Exit::Unreachable)
    }
    pub(super) fn with_items(
        &mut self,
        items: &[ast::WithItem],
        body: &[Stmt],
        is_async: bool,
    ) -> Result<()> {
        let Some((item, rest)) = items.split_first() else {
            return self.suite(body);
        };
        let with_location = (self.line, self.position);
        self.locate(&item.context_expr);
        let manager = (self.line, self.position);
        let obj = self.expr(&item.context_expr)?;
        // Resolve exit before enter, and retain the bound exit method even
        // if the entry call later changes the manager's type.
        let exit = self.sym(
            Op::Special,
            if is_async { "__aexit__" } else { "__exit__" },
            &[obj],
        );
        let enter = self.sym(
            Op::Special,
            if is_async { "__aenter__" } else { "__enter__" },
            &[obj],
        );
        let value = self.op(Op::Call0, 0, &[enter]);
        let value = if is_async {
            self.delegate_from(value, true, 1)
        } else {
            value
        };
        self.protected(
            true,
            |s| {
                if let Some(t) = &item.optional_vars {
                    s.store(t, value)?;
                }
                (s.line, s.position) = with_location;
                s.with_items(rest, body, is_async)
            },
            |s, pending| {
                (s.line, s.position) = with_location;
                // Report the synthetic __exit__ line to tracers. Propagation of
                // the body error still leaves the frame on its last source line.
                s.op(Op::TraceLine, 1, &[]);
                (s.line, s.position) = manager;
                let result = s.imm(abi::NONE);
                s.op(Op::PushError, 0, &[pending]);
                s.protected(
                    false,
                    |s| {
                        let r = s.op(Op::Exit, 0, &[exit, pending]);
                        let r = if is_async {
                            s.delegate_from(r, true, 2)
                        } else {
                            r
                        };
                        let normal = s.new_block();
                        let failed = s.new_block();
                        let suppress = s.new_block();
                        let propagate = s.new_block();
                        s.end(Exit::Test(pending, abi::NONE, suppress, failed));
                        s.start(failed);
                        s.truth(r, suppress, propagate);
                        s.start(suppress);
                        s.assign(result, Rhs::Immediate(abi::NONE));
                        s.go(normal);
                        s.start(propagate);
                        s.copy_to(result, pending);
                        s.go(normal);
                        s.start(normal);
                        Ok(())
                    },
                    |s, ex| {
                        s.op(Op::EndCleanup, 0, &[pending]);
                        Ok(ex)
                    },
                )?;
                Ok(result)
            },
        )?;
        (self.line, self.position) = with_location;
        Ok(())
    }

    pub(super) fn next_value(&mut self, it: Reg, is_async: bool, end: Label) -> Reg {
        if !is_async {
            return self.op(Op::Next, 0, &[it]);
        }
        let outer = self.fail;
        let handler = self.new_block();
        let normal = self.new_block();
        self.fail = handler;
        let value = self.op(Op::AsyncNext, 0, &[it]);
        let value = self.delegate_from(value, true, 3);
        self.go(normal);
        self.fail = outer;
        self.start(handler);
        let ex = self.op(Op::TakeError, 0, &[]);
        let cls = self.sym(Op::Load, "StopAsyncIteration", &[]);
        let hit = self.op(Op::Matches, 0, &[ex, cls]);
        let fail = self.new_block();
        self.end(Exit::Test(hit, abi::TRUE, end, fail));
        self.start(fail);
        self.throw_op(Op::Restore, 0, &[ex]);
        self.start(normal);
        value
    }
    pub(super) fn try_stmt(&mut self, t: &ast::StmtTry) -> Result<()> {
        if t.finalbody.is_empty() {
            return self.try_body(t);
        }
        self.protected(
            true,
            |s| s.try_body(t),
            |s, pending| {
                s.op(Op::PushError, 0, &[pending]);
                s.protected(
                    false,
                    |s| s.suite(&t.finalbody),
                    |s, ex| {
                        s.op(Op::EndCleanup, 0, &[pending]);
                        Ok(ex)
                    },
                )?;
                Ok(pending)
            },
        )
    }
    fn try_body(&mut self, t: &ast::StmtTry) -> Result<()> {
        if t.handlers.is_empty() {
            return self.suite(&t.body);
        }
        let (outer, catch, after) = (self.fail, self.new_block(), self.new_block());
        self.fail = catch;
        self.suite(&t.body)?;
        self.fail = outer;
        self.suite(&t.orelse)?;
        self.go(after);
        self.start(catch);
        let ex = self.op(Op::TakeError, 1, &[]);
        self.op(Op::PushError, 0, &[ex]);
        self.protected(
            false,
            |s| {
                if t.is_star {
                    return s.group_handlers(&t.handlers, ex);
                }
                let done = s.new_block();
                for (i, h) in t.handlers.iter().enumerate() {
                    let ast::ExceptHandler::ExceptHandler(h) = h;
                    s.locate(h);
                    s.trace_line();
                    let next = s.new_block();
                    if let Some(ty) = &h.type_ {
                        let cls = s.expr(ty)?;
                        let hit = s.op(Op::Matches, 0, &[ex, cls]);
                        let body = s.new_block();
                        s.end(Exit::Test(hit, abi::TRUE, body, next));
                        s.start(body);
                    } else if i + 1 < t.handlers.len() {
                        return Err(s.diagnostic(h, "E101", "default except must be last"));
                    }
                    s.handler(h, ex)?;
                    s.go(done);
                    s.start(next);
                }
                s.throw_op(Op::Restore, 1, &[ex]);
                s.start(done);
                Ok(())
            },
            |s, p| {
                s.op(Op::PopError, 0, &[]);
                Ok(p)
            },
        )?;
        self.go(after);
        self.start(after);
        Ok(())
    }
    fn handler(&mut self, h: &ast::ExceptHandlerExceptHandler, ex: Reg) -> Result<()> {
        if let Some(n) = &h.name {
            self.sym(Op::Store, n.as_str(), &[ex]);
            self.protected(
                false,
                |s| s.suite(&h.body),
                |s, p| {
                    s.sym(Op::Unbind, n.as_str(), &[]);
                    Ok(p)
                },
            )
        } else {
            self.suite(&h.body)
        }
    }
    fn group_handlers(&mut self, handlers: &[ast::ExceptHandler], ex: Reg) -> Result<()> {
        let mut rest = ex;
        let raised = self.op(Op::List, 0, &[]);
        for h in handlers {
            let ast::ExceptHandler::ExceptHandler(h) = h;
            self.locate(h);
            self.trace_line();
            let ty = self.expr(h.type_.as_deref().context("missing type in except*")?)?;
            let pair = self.op(Op::SplitGroup, 0, &[rest, ty]);
            let hit = self.op(Op::ItemAt, 0, &[pair]);
            rest = self.op(Op::ItemAt, 1, &[pair]);
            let body = self.new_block();
            let next = self.new_block();
            let failed = self.new_block();
            self.end(Exit::Test(hit, abi::NONE, next, body));
            self.start(body);
            let outer = self.fail;
            self.fail = failed;
            self.op(Op::PushError, 0, &[hit]);
            self.in_star += 1;
            self.protected(
                false,
                |s| s.handler(h, hit),
                |s, p| {
                    s.op(Op::PopError, 0, &[]);
                    Ok(p)
                },
            )?;
            self.in_star -= 1;
            self.fail = outer;
            self.go(next);
            self.start(failed);
            let err = self.op(Op::TakeError, 0, &[]);
            self.op(Op::Append, 0, &[raised, err]);
            self.go(next);
            self.start(next);
        }
        self.op(Op::MergeGroup, 0, &[raised, rest]);
        Ok(())
    }
}
