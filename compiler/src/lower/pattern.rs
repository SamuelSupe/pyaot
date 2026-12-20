use super::*;
use ast::{Pattern, PatternOrKeyword, Singleton};
use std::collections::BTreeMap;

type Captures = BTreeMap<String, Reg>;

fn irrefutable(p: &Pattern) -> Option<&ast::PatternMatchAs> {
    match p {
        Pattern::MatchAs(x) => match x.pattern.as_deref() {
            Some(inner) => irrefutable(inner),
            None => Some(x),
        },
        Pattern::MatchOr(x) => x.patterns.iter().find_map(irrefutable),
        _ => None,
    }
}

fn unreachable_message(capture: &ast::PatternMatchAs) -> String {
    let label = capture
        .name
        .as_ref()
        .map_or_else(|| "wildcard".to_string(), |n| format!("name capture '{n}'"));
    format!("{label} makes remaining patterns unreachable")
}

// Python numeric keys compare across types. Preserve large integers exactly,
// including the distinction between 2**53 + 1 and its nearest float.
fn numeric_key(x: f64) -> Literal {
    use num_traits::FromPrimitive;
    if x.fract() == 0.0
        && let Some(n) = num_bigint::BigInt::from_f64(x)
    {
        return Literal::Int(n.to_string());
    }
    Literal::Float(x.to_bits())
}
impl Lower<'_> {
    fn mapping_literal(&mut self, e: &Expr) -> Result<Option<Literal>> {
        if !Self::immutable_literal(e) {
            if let Expr::BinOp(op) = e
                && matches!(op.op.as_str(), "+" | "-")
                && let Expr::NumberLiteral(imag) = &*op.right
                && let ast::Number::Complex { imag, .. } = imag.value
                && let Some(base) = self.mapping_literal(&op.left)?
            {
                let re = match base {
                    Literal::Int(i) => i.parse::<f64>().context("invalid complex literal")?,
                    Literal::Float(n) => f64::from_bits(n),
                    _ => return Ok(None),
                };
                let im = if op.op.as_str() == "-" { -imag } else { imag };
                return Ok(Some(if im == 0.0 {
                    numeric_key(re)
                } else {
                    Literal::Complex(if re == 0.0 { 0 } else { re.to_bits() }, im.to_bits())
                }));
            }
            return Ok(None);
        }
        let i = self.constant_index(e)?;
        Ok(Some(match self.unit.program.literals[i as usize].clone() {
            Literal::Boolean(b) => Literal::Int(u8::from(b).to_string()),
            Literal::Float(n) => numeric_key(f64::from_bits(n)),
            Literal::Complex(re, im) if f64::from_bits(im) == 0.0 => {
                numeric_key(f64::from_bits(re))
            }
            Literal::Complex(re, im) if f64::from_bits(re) == 0.0 => Literal::Complex(0, im),
            key => key,
        }))
    }
    pub(super) fn match_stmt(&mut self, m: &ast::StmtMatch) -> Result<()> {
        let v = self.expr(&m.subject)?;
        let end = self.new_block();
        for (i, case) in m.cases.iter().enumerate() {
            if i + 1 < m.cases.len()
                && case.guard.is_none()
                && let Some(capture) = irrefutable(&case.pattern)
            {
                return Err(self.diagnostic(capture, "E101", unreachable_message(capture)));
            }
            let next = self.new_block();
            let mut bindings = Captures::new();
            self.locate(&case.pattern);
            self.trace_line();
            self.pattern(&case.pattern, v, next, &mut bindings)?;
            for (n, r) in bindings {
                self.sym(Op::Store, &n, &[r]);
            }
            if let Some(cond) = &case.guard {
                let r = self.expr(cond)?;
                let ok = self.new_block();
                self.truth(r, ok, next);
                self.start(ok);
            }
            self.suite(&case.body)?;
            self.go(end);
            self.start(next);
        }
        self.go(end);
        self.start(end);
        Ok(())
    }
    fn capture(&mut self, map: &mut Captures, n: &ast::Identifier, v: Reg) -> Result<()> {
        if map.insert(n.to_string(), v).is_some() {
            return Err(self.diagnostic(
                n,
                "E101",
                format!("multiple assignments to name '{n}' in pattern"),
            ));
        }
        Ok(())
    }
    fn failed_match(&mut self, r: Reg, failed: Label) {
        let cont = self.new_block();
        self.end(Exit::Test(r, abi::END, failed, cont));
        self.start(cont)
    }
    fn pattern(&mut self, p: &Pattern, v: Reg, failed: Label, map: &mut Captures) -> Result<()> {
        match p {
            Pattern::MatchValue(x) => {
                if matches!(&*x.value, Expr::FString(_) | Expr::TString(_)) {
                    return Err(self.diagnostic(
                        x,
                        "E101",
                        "patterns may only match literals and attribute lookups",
                    ));
                }
                let rhs = self.expr(&x.value)?;
                let b = self.sym(Op::Compare, "==", &[v, rhs]);
                let ok = self.new_block();
                self.truth(b, ok, failed);
                self.start(ok);
            }
            Pattern::MatchSingleton(x) => {
                let value = match x.value {
                    Singleton::True => abi::TRUE,
                    Singleton::False => abi::FALSE,
                    Singleton::None => abi::NONE,
                };
                let ok = self.new_block();
                self.end(Exit::Test(v, value, ok, failed));
                self.start(ok);
            }
            Pattern::MatchAs(x) => {
                if let Some(sub) = &x.pattern {
                    self.pattern(sub, v, failed, map)?
                }
                if let Some(name) = &x.name {
                    if map.contains_key(name.as_str()) {
                        return Err(self.diagnostic(
                            x,
                            "E101",
                            format!("multiple assignments to name '{name}' in pattern"),
                        ));
                    }
                    self.capture(map, name, v)?;
                }
            }
            Pattern::MatchStar(x) => {
                if let Some(name) = &x.name {
                    self.capture(map, name, v)?;
                }
            }
            Pattern::MatchSequence(x) => {
                let star = x
                    .patterns
                    .iter()
                    .position(|pat| matches!(pat, Pattern::MatchStar(_)));
                if x.patterns.len() > 65535
                    || x.patterns
                        .iter()
                        .filter(|p| matches!(p, Pattern::MatchStar(_)))
                        .count()
                        > 1
                {
                    return Err(self.diagnostic(x, "E101", "invalid starred sequence pattern"));
                }
                let discard = |p: &Pattern| match p {
                    Pattern::MatchStar(p) => p.name.is_none(),
                    Pattern::MatchAs(p) => p.name.is_none() && p.pattern.is_none(),
                    _ => false,
                };
                let size = x.patterns.len() as u32;
                let all_discarded = x.patterns.iter().all(discard);
                if all_discarded || star.is_some_and(|i| discard(&x.patterns[i])) {
                    // PySequence_Fast would materialize the entire subject,
                    // including a discarded starred tail. Only request the
                    // length and the indices that are used by a subpattern.
                    let check = if star.is_some() {
                        (1 << 31) | (size - 1)
                    } else {
                        size
                    };
                    let length = self.op(Op::MatchLength, check, &[v]);
                    self.failed_match(length, failed);
                    for (i, pat) in x.patterns.iter().enumerate() {
                        if discard(pat) {
                            continue;
                        }
                        let item = if star.is_some_and(|pos| i > pos) {
                            self.op(Op::MatchSuffix, size - i as u32, &[v, length])
                        } else {
                            self.op(Op::ItemAt, i as u32, &[v])
                        };
                        self.pattern(pat, item, failed, map)?;
                    }
                } else {
                    let k = match star {
                        Some(i) => i as u32 | ((size - i as u32) << 16),
                        None => size,
                    };
                    let values = self.op(Op::MatchSequence, k, &[v]);
                    self.failed_match(values, failed);
                    for (i, pat) in x.patterns.iter().enumerate() {
                        if discard(pat) {
                            continue;
                        }
                        let item = self.op(Op::ItemAt, i as u32, &[values]);
                        self.pattern(pat, item, failed, map)?;
                    }
                }
            }
            Pattern::MatchMapping(x) => {
                let count = x
                    .items
                    .iter()
                    .filter(|item| matches!(item, ast::MappingPatternItem::KeyPatternPair { .. }))
                    .count();
                let values = self.op(Op::MatchMapping, count as u32, &[v]);
                self.failed_match(values, failed);
                if x.items.is_empty() {
                    return Ok(());
                }
                let keys = self.op(Op::List, 0, &[]);
                let mut literals = std::collections::HashSet::new();
                for item in &x.items {
                    if let ast::MappingPatternItem::KeyPatternPair { key, .. } = item {
                        if let Some(value) = self.mapping_literal(key)?
                            && !literals.insert(value)
                        {
                            return Err(self.diagnostic(
                                x,
                                "E101",
                                "mapping pattern checks duplicate key",
                            ));
                        }
                        let k = self.expr(key)?;
                        self.op(Op::Append, 0, &[keys, k]);
                    }
                }
                let matched = self.op(Op::MatchKeys, 0, &[values, keys]);
                self.failed_match(matched, failed);
                let mut index = 0;
                for item in &x.items {
                    match item {
                        ast::MappingPatternItem::KeyPatternPair { pattern, .. } => {
                            let m = self.op(Op::ItemAt, index, &[matched]);
                            index += 1;
                            self.pattern(pattern, m, failed, map)?;
                        }
                        ast::MappingPatternItem::Rest(name) => {
                            let rem = self.op(Op::PatternRest, 0, &[values, keys]);
                            self.capture(map, name, rem)?;
                        }
                    }
                }
            }
            Pattern::MatchClass(x) => {
                let cls = self.expr(&x.cls)?;
                let names = self.op(Op::List, 0, &[]);
                let mut seen = BTreeSet::new();
                for arg in &x.arguments.items {
                    if let PatternOrKeyword::Keyword(kw) = arg {
                        let name = pyaot_unicode::literals::pattern_attr(kw);
                        if !seen.insert(name) {
                            return Err(self.diagnostic(
                                &kw.pattern,
                                "E101",
                                format!("attribute name repeated in class pattern: {name}"),
                            ));
                        }
                        let n = self.text(name);
                        self.op(Op::Append, 0, &[names, n]);
                    }
                }
                let pos = x.arguments.iter_positionals().count() as u32;
                let vs = self.op(Op::MatchClass, pos, &[v, cls, names]);
                self.failed_match(vs, failed);
                for (i, arg) in x.arguments.items.iter().enumerate() {
                    let elem = self.op(Op::ItemAt, i as u32, &[vs]);
                    self.pattern(arg.pattern(), elem, failed, map)?;
                }
            }
            Pattern::MatchOr(x) => {
                let done = self.new_block();
                let mut unified = Captures::new();
                for (i, alt) in x.patterns.iter().enumerate() {
                    if i + 1 < x.patterns.len()
                        && let Some(capture) = irrefutable(alt)
                    {
                        return Err(self.diagnostic(capture, "E101", unreachable_message(capture)));
                    }
                    let next = if i + 1 == x.patterns.len() {
                        failed
                    } else {
                        self.new_block()
                    };
                    let mut part = Captures::new();
                    self.pattern(alt, v, next, &mut part)?;
                    if i == 0 {
                        for name in part.keys() {
                            unified.insert(name.clone(), self.reg());
                        }
                    }
                    if part.keys().ne(unified.keys()) {
                        return Err(self.diagnostic(
                            p,
                            "E101",
                            "alternative patterns bind different names",
                        ));
                    }
                    for (n, r) in part {
                        self.copy_to(unified[&n], r);
                    }
                    self.go(done);
                    if next != failed {
                        self.start(next);
                    }
                }
                self.start(done);
                for (name, r) in unified {
                    if map.insert(name, r).is_some() {
                        return Err(self.diagnostic(p, "E101", "duplicate pattern binding"));
                    }
                }
            }
        }
        Ok(())
    }
}
