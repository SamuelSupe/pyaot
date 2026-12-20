use super::*;
use ast::{Stmt, TypeParam};

impl Tree<'_> {
    fn param(&self, arg: &ast::Parameter, end: TextSize) -> Py {
        self.node(
            "arg",
            TextRange::new(arg.name.start(), arg.end()),
            [
                ident(&arg.name),
                self.opt(arg.annotation.as_deref())?,
                self.trailing(end, true),
            ],
        )
    }
    pub(super) fn params(&self, params: Option<&ast::Parameters>) -> Py {
        let Some(p) = params else {
            return self.plain(
                "arguments",
                [
                    empty(),
                    empty(),
                    V::NONE,
                    empty(),
                    empty(),
                    V::NONE,
                    empty(),
                ],
            );
        };
        let parameters =
            |seq: &[ast::ParameterWithDefault]| list(seq, |x| self.param(&x.parameter, x.end()));
        let optional =
            |v: Option<&ast::Parameter>| v.map_or(Ok(V::NONE), |x| self.param(x, x.end()));
        let defaults = p
            .posonlyargs
            .iter()
            .chain(&p.args)
            .filter_map(|a| a.default.as_deref());
        self.plain(
            "arguments",
            [
                parameters(&p.posonlyargs)?,
                parameters(&p.args)?,
                optional(p.vararg.as_deref())?,
                parameters(&p.kwonlyargs)?,
                list(&p.kwonlyargs, |a| self.opt(a.default.as_deref()))?,
                optional(p.kwarg.as_deref())?,
                list(defaults, |x| self.expr(x))?,
            ],
        )
    }
    fn type_params(&self, params: Option<&ast::TypeParams>) -> Py {
        let Some(p) = params else { return Ok(empty()) };
        list(&p.type_params, |t| match t {
            TypeParam::TypeVar(v) => self.node(
                "TypeVar",
                t,
                [
                    ident(&v.name),
                    self.opt(v.bound.as_deref())?,
                    self.opt(v.default.as_deref())?,
                ],
            ),
            TypeParam::TypeVarTuple(v) => self.node(
                "TypeVarTuple",
                t,
                [ident(&v.name), self.opt(v.default.as_deref())?],
            ),
            TypeParam::ParamSpec(v) => self.node(
                "ParamSpec",
                t,
                [ident(&v.name), self.opt(v.default.as_deref())?],
            ),
        })
    }
    fn decorators(&self, seq: &[ast::Decorator]) -> Py {
        list(seq, |d| self.expr(&d.expression))
    }
    fn aliases(&self, items: &[ast::Alias]) -> Py {
        list(items, |item| {
            self.node("alias", item, [ident(&item.name), opt_id(&item.asname)])
        })
    }
    pub(super) fn stmts(&self, items: &[Stmt]) -> Py {
        let iter = items
            .iter()
            .filter(|x| !(self.optimize > 0 && matches!(x, Stmt::Assert(_))));
        list(iter, |s| self.stmt(s))
    }
    fn stmt(&self, s: &Stmt) -> Py {
        self.nested(|| match s {
            Stmt::FunctionDef(x) => self.node(
                if x.is_async {
                    "AsyncFunctionDef"
                } else {
                    "FunctionDef"
                },
                s,
                [
                    ident(&x.name),
                    self.params(Some(&x.parameters))?,
                    self.stmts(&x.body)?,
                    self.decorators(&x.decorator_list)?,
                    self.opt(x.returns.as_deref())?,
                    self.header_comment(x.parameters.end(), &x.body, true)?,
                    self.type_params(x.type_params.as_deref())?,
                ],
            ),
            Stmt::ClassDef(x) => {
                let (bases, keywords) = if let Some(a) = &x.arguments {
                    (self.exprs(&a.args)?, self.keywords(a)?)
                } else {
                    (empty(), empty())
                };
                self.node(
                    "ClassDef",
                    s,
                    [
                        ident(&x.name),
                        bases,
                        keywords,
                        self.stmts(&x.body)?,
                        self.decorators(&x.decorator_list)?,
                        self.type_params(x.type_params.as_deref())?,
                    ],
                )
            }
            Stmt::Return(x) => self.node("Return", s, [self.opt(x.value.as_deref())?]),
            Stmt::Delete(x) => self.node("Delete", s, [self.exprs(&x.targets)?]),
            Stmt::Assign(x) => self.node(
                "Assign",
                s,
                [
                    self.exprs(&x.targets)?,
                    self.expr(&x.value)?,
                    self.trailing(x.end(), false),
                ],
            ),
            Stmt::TypeAlias(x) => self.node(
                "TypeAlias",
                s,
                [
                    self.expr(&x.name)?,
                    self.type_params(x.type_params.as_deref())?,
                    self.expr(&x.value)?,
                ],
            ),
            Stmt::AugAssign(x) => self.node(
                "AugAssign",
                s,
                [
                    self.expr(&x.target)?,
                    self.operator(x.op)?,
                    self.expr(&x.value)?,
                ],
            ),
            Stmt::AnnAssign(x) => self.node(
                "AnnAssign",
                s,
                [
                    self.expr(&x.target)?,
                    self.expr(&x.annotation)?,
                    self.opt(x.value.as_deref())?,
                    V::int(x.simple.into()),
                ],
            ),
            Stmt::For(x) => self.node(
                if x.is_async { "AsyncFor" } else { "For" },
                s,
                [
                    self.expr(&x.target)?,
                    self.expr(&x.iter)?,
                    self.stmts(&x.body)?,
                    self.stmts(&x.orelse)?,
                    self.header_comment(x.iter.end(), &x.body, false)?,
                ],
            ),
            Stmt::While(x) => self.node(
                "While",
                s,
                [
                    self.expr(&x.test)?,
                    self.stmts(&x.body)?,
                    self.stmts(&x.orelse)?,
                ],
            ),
            Stmt::If(x) => {
                let mut tail = empty();
                for clause in x.elif_else_clauses.iter().rev() {
                    let body = self.stmts(&clause.body)?;
                    tail = if let Some(test) = &clause.test {
                        V::list(vec![self.node(
                            "If",
                            TextRange::new(clause.start(), s.end()),
                            [self.expr(test)?, body, tail],
                        )?])
                    } else {
                        body
                    };
                }
                self.node("If", s, [self.expr(&x.test)?, self.stmts(&x.body)?, tail])
            }
            Stmt::With(x) => {
                let items = list(&x.items, |i| {
                    self.plain(
                        "withitem",
                        [
                            self.expr(&i.context_expr)?,
                            self.opt(i.optional_vars.as_deref())?,
                        ],
                    )
                })?;
                self.node(
                    if x.is_async { "AsyncWith" } else { "With" },
                    s,
                    [
                        items,
                        self.stmts(&x.body)?,
                        self.header_comment(x.start(), &x.body, false)?,
                    ],
                )
            }
            Stmt::Match(x) => {
                let cases = list(&x.cases, |c| {
                    self.plain(
                        "match_case",
                        [
                            self.pattern(&c.pattern)?,
                            self.opt(c.guard.as_deref())?,
                            self.stmts(&c.body)?,
                        ],
                    )
                })?;
                self.node("Match", s, [self.expr(&x.subject)?, cases])
            }
            Stmt::Raise(x) => self.node(
                "Raise",
                s,
                [self.opt(x.exc.as_deref())?, self.opt(x.cause.as_deref())?],
            ),
            Stmt::Try(x) => {
                let handlers = list(&x.handlers, |h| {
                    let ast::ExceptHandler::ExceptHandler(e) = h;
                    self.node(
                        "ExceptHandler",
                        h,
                        [
                            self.opt(e.type_.as_deref())?,
                            opt_id(&e.name),
                            self.stmts(&e.body)?,
                        ],
                    )
                })?;
                self.node(
                    if x.is_star { "TryStar" } else { "Try" },
                    s,
                    [
                        self.stmts(&x.body)?,
                        handlers,
                        self.stmts(&x.orelse)?,
                        self.stmts(&x.finalbody)?,
                    ],
                )
            }
            Stmt::Assert(x) => self.node(
                "Assert",
                s,
                [self.expr(&x.test)?, self.opt(x.msg.as_deref())?],
            ),
            Stmt::Import(x) => self.node(
                "Import",
                s,
                [self.aliases(&x.names)?, V::int(x.is_lazy.into())],
            ),
            Stmt::ImportFrom(x) => self.node(
                "ImportFrom",
                s,
                [
                    opt_id(&x.module),
                    self.aliases(&x.names)?,
                    V::int(x.level.into()),
                    V::int(x.is_lazy.into()),
                ],
            ),
            Stmt::Global(x) => {
                self.node("Global", s, [V::list(x.names.iter().map(ident).collect())])
            }
            Stmt::Nonlocal(x) => self.node(
                "Nonlocal",
                s,
                [V::list(x.names.iter().map(ident).collect())],
            ),
            Stmt::Expr(x) => self.node("Expr", s, [self.expr(&x.value)?]),
            Stmt::Pass(_) => self.node("Pass", s, []),
            Stmt::Break(_) => self.node("Break", s, []),
            Stmt::Continue(_) => self.node("Continue", s, []),
            Stmt::IpyEscapeCommand(_) => {
                Err(err("SyntaxError", "IPython commands are not Python syntax"))
            }
        })
    }
}
