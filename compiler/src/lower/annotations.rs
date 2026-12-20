//! PEP 649-style lazy expressions: a thunk is a compiled zero-argument
//! function. It has lexical access to the defining class and type parameters.
use super::*;

impl Lower<'_> {
    pub(super) fn check_annotation_scope(&self, e: &Expr, context: &str) -> Result<()> {
        #[derive(Default)]
        struct Forbidden<'a>(Option<(&'a Expr, &'static str)>);
        impl<'a> Visitor<'a> for Forbidden<'a> {
            fn visit_expr(&mut self, e: &'a Expr) {
                if self.0.is_some() {
                    return;
                }
                match e {
                    Expr::Named(_) => self.0 = Some((e, "named expression")),
                    Expr::Yield(_) => self.0 = Some((e, "yield expression")),
                    Expr::YieldFrom(_) => self.0 = Some((e, "yield from expression")),
                    Expr::Await(_) => self.0 = Some((e, "await expression")),
                    Expr::Lambda(l) => {
                        if let Some(params) = &l.parameters {
                            for p in params.iter_non_variadic_params() {
                                if let Some(value) = p.default() {
                                    self.visit_expr(value)
                                }
                            }
                        }
                    }
                    _ => ast::visitor::walk_expr(self, e),
                }
            }
        }
        let mut check = Forbidden::default();
        check.visit_expr(e);
        if let Some((bad, what)) = check.0 {
            return Err(self.diagnostic(
                bad,
                "E101",
                format!("{what} cannot be used within {context}"),
            ));
        }
        Ok(())
    }
    pub(super) fn thunk(&mut self, value: &Expr, types: Reg) -> Result<Reg> {
        let annotation_text = Some(match value {
            Expr::StringLiteral(s) => s.value.to_str().to_owned(),
            _ => self
                .src
                .spelling(value.start().to_usize(), value.end().to_usize()),
        });
        let code = Code {
            name: "__annotate__".into(),
            scope: Scope::Function,
            line: self.pos(value),
            annotation_text,
            ..Default::default()
        };
        let mut bindings = Bindings::for_code(&code, &self.private);
        bindings.visit_expr(value);
        let id = self.child(code, bindings, |s| {
            // A starred vararg annotation (or variadic type parameter
            // default) unpacks exactly one value when its thunk is read.
            let r = if let Expr::Starred(star) = value {
                let iterable = s.expr(&star.value)?;
                let one = s.op(Op::Unpack, 1, &[iterable]);
                s.op(Op::ItemAt, 0, &[one])
            } else {
                s.expr(value)?
            };
            s.end(Exit::Return(r));
            Ok(())
        })?;
        Ok(self.op(Op::MakeThunk, id, &[types]))
    }
    pub(super) fn string_annotations(&self) -> bool {
        self.src.body.iter().any(|stmt|matches!(stmt,Stmt::ImportFrom(from)
            if from.module.as_ref().is_some_and(|n|n.as_str()=="__future__")&&from.names.iter().any(|a|a.name.as_str()=="annotations")))
    }
    pub(super) fn annotation(&mut self, e: &Expr, types: Reg) -> Result<Reg> {
        self.check_annotation_scope(e, "an annotation")?;
        if self.string_annotations() {
            let spelling = match e {
                Expr::StringLiteral(s) => {
                    pyaot_unicode::text::quote(s.value.to_str(), false, false)
                }
                _ => self.src.spelling(e.start().to_usize(), e.end().to_usize()),
            };
            return Ok(self.text(&spelling));
        }
        self.thunk(e, types)
    }
    pub(super) fn type_params(
        &mut self,
        params: Option<&ast::TypeParams>,
    ) -> Result<(Reg, HashMap<String, Reg>)> {
        let mut regs = HashMap::new();
        let Some(params) = params else {
            return Ok((self.imm(abi::NONE), regs));
        };
        let scope = self.op(Op::Dict, 0, &[]);
        let mut has_default = false;
        for p in params {
            let name = p.name().as_str();
            if has_default && p.default().is_none() {
                return Err(self.diagnostic(
                    p,
                    "E101",
                    format!("non-default type parameter '{name}' follows default type parameter"),
                ));
            }
            has_default |= p.default().is_some();
            if regs.contains_key(name) {
                return Err(self.diagnostic(
                    p,
                    "E101",
                    format!("duplicate type parameter '{name}'"),
                ));
            }
            let key = self.text(name);
            let (kind, bound) = match p {
                ast::TypeParam::TypeVar(t) => {
                    let kind = if matches!(t.bound.as_deref(), Some(Expr::Tuple(_))) {
                        3
                    } else {
                        0
                    };
                    (kind, t.bound.as_deref())
                }
                ast::TypeParam::ParamSpec(_) => (1, None),
                ast::TypeParam::TypeVarTuple(_) => (2, None),
            };
            let bound = if let Some(e) = bound {
                self.check_annotation_scope(
                    e,
                    if kind == 3 {
                        "a TypeVar constraint"
                    } else {
                        "a TypeVar bound"
                    },
                )?;
                self.thunk(e, scope)?
            } else {
                self.imm(abi::NONE)
            };
            let default = if let Some(e) = p.default() {
                self.check_annotation_scope(e, "a type parameter default")?;
                self.thunk(e, scope)?
            } else {
                self.imm(abi::NONE)
            };
            let param = self.op(Op::TypeParameter, kind, &[key, bound, default]);
            let binding = self.text(&abi::mangle(&self.private, name));
            self.op(Op::Put, 0, &[scope, binding, param]);
            regs.insert(name.to_owned(), param);
        }
        Ok((scope, regs))
    }
    pub(super) fn function(
        &mut self,
        id: u32,
        p: Option<&ast::Parameters>,
        returns: Option<&Expr>,
        types: Reg,
    ) -> Result<Reg> {
        let defaults = self.op(Op::Dict, 0, &[]);
        let annotations = self.op(Op::Dict, 0, &[]);
        if let Some(params) = p {
            for param in params.iter_non_variadic_params() {
                if let Some(e) = param.default() {
                    let r = self.expr(e)?;
                    self.sym(
                        Op::Keyword,
                        &abi::mangle(&self.private, param.name().as_str()),
                        &[defaults, r],
                    );
                }
            }
            for param in params
                .posonlyargs
                .iter()
                .chain(&params.args)
                .map(|v| &v.parameter)
                .chain(params.vararg.as_deref())
                .chain(params.kwonlyargs.iter().map(|v| &v.parameter))
                .chain(params.kwarg.as_deref())
            {
                if let Some(e) = &param.annotation {
                    let r = self.annotation(e, types)?;
                    self.sym(
                        Op::Keyword,
                        &abi::mangle(&self.private, param.name.as_str()),
                        &[annotations, r],
                    );
                }
            }
        }
        if let Some(e) = returns {
            let r = self.annotation(e, types)?;
            self.sym(Op::Keyword, "return", &[annotations, r]);
        }
        Ok(self.op(Op::Function, id, &[defaults, annotations, types]))
    }
}
