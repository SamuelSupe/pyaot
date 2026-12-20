use super::*;
use ast::{MappingPatternItem, Pattern, PatternOrKeyword, Singleton};

impl Tree<'_> {
    pub(super) fn pattern(&self, p: &Pattern) -> Py {
        self.nested(|| match p {
            Pattern::MatchValue(x) => self.node("MatchValue", p, [self.expr(&x.value)?]),
            Pattern::MatchSingleton(x) => self.node(
                "MatchSingleton",
                p,
                [match x.value {
                    Singleton::None => V::NONE,
                    Singleton::True => V::TRUE,
                    Singleton::False => V::FALSE,
                }],
            ),
            Pattern::MatchSequence(x) => self.node(
                "MatchSequence",
                p,
                [list(&x.patterns, |a| self.pattern(a))?],
            ),
            Pattern::MatchMapping(x) => {
                let mut keys = vec![];
                let mut patterns = vec![];
                let mut rest = V::NONE;
                for item in &x.items {
                    match item {
                        MappingPatternItem::KeyPatternPair { key, pattern } => {
                            keys.push(self.expr(key)?);
                            patterns.push(self.pattern(pattern)?);
                        }
                        MappingPatternItem::Rest(name) => rest = ident(name),
                    }
                }
                self.node("MatchMapping", p, [V::list(keys), V::list(patterns), rest])
            }
            Pattern::MatchClass(x) => {
                let mut args = vec![];
                let mut names = vec![];
                let mut values = vec![];
                for item in &x.arguments.items {
                    match item {
                        PatternOrKeyword::Pattern(q) => args.push(self.pattern(q)?),
                        PatternOrKeyword::Keyword(k) => {
                            names.push(V::str(pyaot_unicode::literals::pattern_attr(k)));
                            values.push(self.pattern(&k.pattern)?);
                        }
                    }
                }
                self.node(
                    "MatchClass",
                    p,
                    [
                        self.expr(&x.cls)?,
                        V::list(args),
                        V::list(names),
                        V::list(values),
                    ],
                )
            }
            Pattern::MatchStar(x) => self.node("MatchStar", p, [opt_id(&x.name)]),
            Pattern::MatchAs(x) => self.node(
                "MatchAs",
                p,
                [
                    x.pattern
                        .as_deref()
                        .map_or(Ok(V::NONE), |q| self.pattern(q))?,
                    opt_id(&x.name),
                ],
            ),
            Pattern::MatchOr(x) => {
                self.node("MatchOr", p, [list(&x.patterns, |a| self.pattern(a))?])
            }
        })
    }
}
