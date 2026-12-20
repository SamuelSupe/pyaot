use super::*;
use ast::{Expr, InterpolatedStringElement as Part, Number};

impl Tree<'_> {
    pub(super) fn exprs(&self, items: &[Expr]) -> Py {
        list(items, |e| self.expr(e))
    }
    pub(super) fn opt(&self, item: Option<&Expr>) -> Py {
        item.map_or(Ok(V::NONE), |e| self.expr(e))
    }
    pub(super) fn keywords(&self, arguments: &ast::Arguments) -> Py {
        list(&arguments.keywords, |k| {
            self.node("keyword", k, [opt_id(&k.arg), self.expr(&k.value)?])
        })
    }
    fn generators(&self, seq: &[ast::Comprehension]) -> Py {
        list(seq, |g| {
            self.plain(
                "comprehension",
                [
                    self.expr(&g.target)?,
                    self.expr(&g.iter)?,
                    self.exprs(&g.ifs)?,
                    V::int(g.is_async.into()),
                ],
            )
        })
    }
    fn number(&self, literal: &ast::ExprNumberLiteral) -> Py {
        Ok(match &literal.value {
            Number::Float(x) => V::float(*x),
            Number::Complex { real, imag } => V::complex(*real, *imag),
            Number::Int(n) => {
                if let Some(x) = n.as_i64() {
                    V::int(x)
                } else {
                    let token = self.text[literal.range()]
                        .replace('_', "")
                        .to_ascii_lowercase();
                    let (base, digits) = match token.get(..2) {
                        Some("0x") => (16, &token[2..]),
                        Some("0o") => (8, &token[2..]),
                        Some("0b") => (2, &token[2..]),
                        _ => (10, &*token),
                    };
                    if base == 10 && self.vm.max_digits != 0 && digits.len() > self.vm.max_digits {
                        return Err(err(
                            "SyntaxError",
                            format!(
                                "Exceeds the limit ({} digits) for integer string conversion: value has {} digits; use sys.set_int_max_str_digits() to increase the limit - Consider hexadecimal for huge integer literals to avoid decimal conversion limits.",
                                self.vm.max_digits,
                                digits.len()
                            ),
                        ));
                    }
                    V::big(
                        BigInt::parse_bytes(digits.as_bytes(), base)
                            .ok_or_else(|| value_error("invalid integer literal"))?,
                    )
                }
            }
        })
    }
    pub(super) fn expr(&self, e: &Expr) -> Py {
        self.nested(|| match e {
            Expr::BoolOp(x) => {
                self.node("BoolOp", e, [self.operator(x.op)?, self.exprs(&x.values)?])
            }
            Expr::Named(x) => self.node(
                "NamedExpr",
                e,
                [self.expr(&x.target)?, self.expr(&x.value)?],
            ),
            Expr::BinOp(x) => self.node(
                "BinOp",
                e,
                [
                    self.expr(&x.left)?,
                    self.operator(x.op)?,
                    self.expr(&x.right)?,
                ],
            ),
            Expr::UnaryOp(x) => {
                self.node("UnaryOp", e, [self.operator(x.op)?, self.expr(&x.operand)?])
            }
            Expr::Lambda(x) => self.node(
                "Lambda",
                e,
                [self.params(x.parameters.as_deref())?, self.expr(&x.body)?],
            ),
            Expr::If(x) => self.node(
                "IfExp",
                e,
                [
                    self.expr(&x.test)?,
                    self.expr(&x.body)?,
                    self.expr(&x.orelse)?,
                ],
            ),
            Expr::Dict(x) => self.node(
                "Dict",
                e,
                [
                    list(&x.items, |p| self.opt(p.key.as_ref()))?,
                    list(&x.items, |p| self.expr(&p.value))?,
                ],
            ),
            Expr::Set(x) => self.node("Set", e, [self.exprs(&x.elts)?]),
            Expr::ListComp(x) => self.node(
                "ListComp",
                e,
                [self.expr(&x.elt)?, self.generators(&x.generators)?],
            ),
            Expr::SetComp(x) => self.node(
                "SetComp",
                e,
                [self.expr(&x.elt)?, self.generators(&x.generators)?],
            ),
            Expr::DictComp(x) => {
                let (key, value) = if let Some(k) = &x.key {
                    (self.expr(k)?, self.expr(&x.value)?)
                } else {
                    (self.expr(&x.value)?, V::NONE)
                };
                self.node("DictComp", e, [key, value, self.generators(&x.generators)?])
            }
            Expr::Generator(x) => self.node(
                "GeneratorExp",
                e,
                [self.expr(&x.elt)?, self.generators(&x.generators)?],
            ),
            Expr::Await(x) => self.node("Await", e, [self.expr(&x.value)?]),
            Expr::Yield(x) => self.node("Yield", e, [self.opt(x.value.as_deref())?]),
            Expr::YieldFrom(x) => self.node("YieldFrom", e, [self.expr(&x.value)?]),
            Expr::Compare(x) => self.node(
                "Compare",
                e,
                [
                    self.expr(&x.operands[0])?,
                    list(&*x.ops, |op| self.operator(op))?,
                    self.exprs(&x.operands[1..])?,
                ],
            ),
            Expr::Call(x) => self.node(
                "Call",
                e,
                [
                    self.expr(&x.func)?,
                    self.exprs(&x.arguments.args)?,
                    self.keywords(&x.arguments)?,
                ],
            ),
            Expr::StringLiteral(x) => {
                let kind = if self.text[e.range()].starts_with('u') {
                    V::str("u")
                } else {
                    V::NONE
                };
                self.node("Constant", e, [V::str(x.value.to_str()), kind])
            }
            Expr::BytesLiteral(x) => self.node(
                "Constant",
                e,
                [V::bytes(x.value.bytes().collect()), V::NONE],
            ),
            Expr::NumberLiteral(x) => self.node("Constant", e, [self.number(x)?, V::NONE]),
            Expr::BooleanLiteral(x) => self.node("Constant", e, [V::bool(x.value), V::NONE]),
            Expr::NoneLiteral(_) => self.node("Constant", e, [V::NONE, V::NONE]),
            Expr::EllipsisLiteral(_) => self.node("Constant", e, [V::ellipsis(), V::NONE]),
            Expr::FString(x) => {
                let mut parts = vec![];
                for part in x.value.iter() {
                    match part {
                        ast::FStringPartRef::Literal(l) => {
                            self.literal_part(&mut parts, &l.value, l.range())?
                        }
                        ast::FStringPartRef::FString(f) => {
                            self.parts(&mut parts, &f.elements, false)?
                        }
                    }
                }
                self.node("JoinedStr", e, [V::list(parts)])
            }
            Expr::TString(x) => {
                let mut parts = vec![];
                for t in x.value.iter() {
                    self.parts(&mut parts, &t.elements, true)?;
                }
                self.node("TemplateStr", e, [V::list(parts)])
            }
            Expr::Attribute(x) => self.node(
                "Attribute",
                e,
                [self.expr(&x.value)?, ident(&x.attr), self.operator(x.ctx)?],
            ),
            Expr::Subscript(x) => self.node(
                "Subscript",
                e,
                [
                    self.expr(&x.value)?,
                    self.expr(&x.slice)?,
                    self.operator(x.ctx)?,
                ],
            ),
            Expr::Starred(x) => {
                self.node("Starred", e, [self.expr(&x.value)?, self.operator(x.ctx)?])
            }
            Expr::Name(x) if self.optimize > 0 && x.id.as_str() == "__debug__" => {
                self.node("Constant", e, [V::FALSE, V::NONE])
            }
            Expr::Name(x) => {
                let id = x.id.as_str();
                let normalized = if id.is_ascii() {
                    None
                } else {
                    pyaot_unicode::normalize("NFKC", id)
                };
                let id = normalized.as_deref().unwrap_or(id);
                if matches!(id, "True" | "False" | "None") {
                    return Err(value_error(format!(
                        "identifier field can't represent '{id}' constant"
                    )));
                }
                let name = self
                    .vm
                    .interned
                    .borrow()
                    .get(id)
                    .and_then(std::rc::Weak::upgrade)
                    .map_or_else(|| V::str(id), V::from_rc);
                self.node("Name", e, [name, self.operator(x.ctx)?])
            }
            Expr::List(x) => self.node("List", e, [self.exprs(&x.elts)?, self.operator(x.ctx)?]),
            Expr::Tuple(x) => self.node("Tuple", e, [self.exprs(&x.elts)?, self.operator(x.ctx)?]),
            Expr::Slice(x) => self.node(
                "Slice",
                e,
                [
                    self.opt(x.lower.as_deref())?,
                    self.opt(x.upper.as_deref())?,
                    self.opt(x.step.as_deref())?,
                ],
            ),
            Expr::IpyEscapeCommand(_) => {
                Err(err("SyntaxError", "IPython commands are not Python syntax"))
            }
        })
    }
    fn literal_part(&self, parts: &mut Vec<V>, s: &str, range: TextRange) -> Py<()> {
        if s.is_empty() {
            return Ok(());
        }
        if let Some(last) = parts
            .last()
            .filter(|p| p.type_name() == "Constant")
            .and_then(V::attrs)
            && let Some(old) = last.attr("value")
            && let Some(prev) = old.text()
        {
            last.put("value", V::str(format!("{prev}{s}")));
            let (end, col) = self.point(range.end());
            last.put("end_lineno", V::int(end));
            last.put("end_col_offset", V::int(col));
        } else {
            parts.push(self.node("Constant", range, [V::str(s), V::NONE])?);
        }
        Ok(())
    }
    fn parts(
        &self,
        parts: &mut Vec<V>,
        items: &ast::InterpolatedStringElements,
        template: bool,
    ) -> Py<()> {
        for part in items {
            match part {
                Part::Literal(l) => self.literal_part(parts, &l.value, l.range())?,
                Part::Interpolation(x) => {
                    if let Some(t) = &x.debug_text {
                        self.literal_part(parts, t.as_str(), x.range())?;
                    }
                    let expr = self.expr(&x.expression)?;
                    let conv = x.conversion.to_byte().map_or(
                        if x.debug_text.is_some() && x.format_spec.is_none() {
                            114
                        } else {
                            -1
                        },
                        i64::from,
                    );
                    let spec = if let Some(spec) = &x.format_spec {
                        let mut vals = vec![];
                        self.parts(&mut vals, &spec.elements, false)?;
                        self.node("JoinedStr", spec.as_ref(), [V::list(vals)])?
                    } else {
                        V::NONE
                    };
                    if template {
                        let start = x.start().to_usize() + 1;
                        let end = x.expression.end().to_usize();
                        let extra = self.text[end..x.end().to_usize()]
                            .find(['!', ':', '=', '}'])
                            .unwrap_or(0);
                        parts.push(self.node(
                            "Interpolation",
                            x,
                            [
                                expr,
                                V::str(&self.text[start..end + extra]),
                                V::int(conv),
                                spec,
                            ],
                        )?);
                    } else {
                        parts.push(self.node("FormattedValue", x, [expr, V::int(conv), spec])?);
                    }
                }
            }
        }
        Ok(())
    }
}
