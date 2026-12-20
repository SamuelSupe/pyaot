//! Immutable literal tables become data. Only tuples and scalar atoms can be
//! shared. A list, set, or dictionary is allocated anew on each evaluation.
use super::*;
use ast::Number;
use num_bigint::BigInt;

impl Lower<'_> {
    pub(super) fn immutable_literal(e: &Expr) -> bool {
        match e {
            Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_) => true,
            Expr::Tuple(x) => x.elts.iter().all(Self::immutable_literal),
            Expr::UnaryOp(x) => {
                matches!(x.op.as_str(), "+" | "-") && matches!(&*x.operand, Expr::NumberLiteral(_))
            }
            _ => false,
        }
    }
    pub(super) fn number_literal(
        &self,
        n: &ast::ExprNumberLiteral,
        negative: bool,
    ) -> Result<Literal> {
        Ok(match &n.value {
            Number::Int(v) => {
                let value = if let Some(i) = v.as_i64() {
                    BigInt::from(i)
                } else {
                    let raw = self.src.text[n.range()]
                        .replace('_', "")
                        .to_ascii_lowercase();
                    let (base, digits) = match raw.get(..2) {
                        Some("0x") => (16, &raw[2..]),
                        Some("0b") => (2, &raw[2..]),
                        Some("0o") => (8, &raw[2..]),
                        _ => (10, &raw[..]),
                    };
                    if base == 10 && digits.len() > 4300 {
                        return Err(self.diagnostic(
                            n,
                            "E101",
                            "decimal integer literal exceeds the 4300 digit limit",
                        ));
                    }
                    BigInt::parse_bytes(digits.as_bytes(), base)
                        .context("invalid integer literal")?
                };
                Literal::Int(if negative { -value } else { value }.to_string())
            }
            Number::Float(f) => Literal::Float(if negative { -*f } else { *f }.to_bits()),
            Number::Complex { real, imag } => {
                let (x, y) = if negative {
                    (-*real, -*imag)
                } else {
                    (*real, *imag)
                };
                Literal::Complex(x.to_bits(), y.to_bits())
            }
        })
    }
    pub(super) fn constant_index(&mut self, e: &Expr) -> Result<u32> {
        let lit = match e {
            Expr::NoneLiteral(_) => Literal::None,
            Expr::EllipsisLiteral(_) => Literal::Ellipsis,
            Expr::BooleanLiteral(x) => Literal::Boolean(x.value),
            Expr::NumberLiteral(x) => self.number_literal(x, false)?,
            Expr::StringLiteral(x) => Literal::Text(x.value.to_str().to_owned()),
            Expr::BytesLiteral(x) => Literal::Bytes(x.value.bytes().collect()),
            Expr::Tuple(x) => Literal::Tuple(
                x.elts
                    .iter()
                    .map(|item| self.constant_index(item))
                    .collect::<Result<_>>()?,
            ),
            Expr::UnaryOp(x) => {
                let Expr::NumberLiteral(n) = &*x.operand else {
                    bail!("expected numeric literal")
                };
                self.number_literal(n, x.op.as_str() == "-")?
            }
            _ => bail!("mutable expression in constant pool"),
        };
        Ok(self.unit.literal(lit))
    }
    pub(super) fn constant_sequence(&mut self, items: &[Expr]) -> Result<Reg> {
        let ids = items
            .iter()
            .map(|e| self.constant_index(e))
            .collect::<Result<_>>()?;
        Ok(self.ct(Literal::Tuple(ids)))
    }
}
