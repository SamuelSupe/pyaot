//! Distinguish a missing default from a missing value at a call site.
use super::{Error, K, ParseError, Ranged, Site, Token, at, boundary};

pub(super) fn refine(stmt: &[Token], index: usize, error: &ParseError) -> Site {
    let (left, right) = stmt.split_at(index);
    let next = || right.get(1).map(Token::kind);
    match &error.error {
        Error::ExpectedExpression if left.last()?.kind() == K::Equal => {
            if !matches!(right.first()?.kind(), K::Rpar | K::Comma | K::Colon) {
                return None;
            }
            let opener = boundary(left, |kind| kind == K::Lambda)?;
            match left[opener].kind() {
                K::Lambda => at(left.last()?, "expected default value expression"),
                K::Lpar => {
                    let header = &left[..opener];
                    let def = header.first()?.kind() == K::Def
                        || (header.first()?.kind() == K::Async && header.get(1)?.kind() == K::Def);
                    if def && !header.iter().any(|t| t.kind() == K::Lpar) {
                        return at(left.last()?, "expected default value expression");
                    }
                    let [.., name, _] = left else { return None };
                    if name.kind() == K::Identifier {
                        return at(name, "expected argument value expression");
                    }
                    None
                }
                _ => None,
            }
        }
        Error::NonDefaultParamAfterDefaultParam => {
            let eq = right
                .iter()
                .take_while(|t| t.start() < error.end())
                .last()?;
            if eq.kind() == K::Equal {
                return at(eq, "expected default value expression");
            }
            None
        }
        Error::ExpectedKeywordParam
            if matches!(next(), Some(K::None | K::True | K::False | K::Colon)) =>
        {
            at(
                right.get(1)?,
                if next() == Some(K::Colon) {
                    "named parameters must follow bare *"
                } else {
                    "invalid syntax"
                },
            )
        }
        Error::InvalidAnnotatedAssignmentTarget | Error::OtherError(_)
            if right.first()?.kind() == K::Lambda =>
        {
            // With malformed parameters, recovery can reinterpret the lambda's
            // colon as introducing a variable annotation.
            let params = &right[..right.partition_point(|t| t.start() < error.end())];
            for pair in params.windows(2) {
                if matches!(pair[0].kind(), K::Lambda | K::Comma) && pair[1].kind() == K::Lpar {
                    return at(
                        &pair[1],
                        "Lambda expression parameters cannot be parenthesized",
                    );
                }
            }
            for triple in params.windows(3) {
                if triple[1].kind() == K::Identifier && triple[2].kind() == K::Equal {
                    match triple[0].kind() {
                        K::Star => {
                            return at(
                                &triple[2],
                                "var-positional parameter cannot have default value",
                            );
                        }
                        K::DoubleStar => {
                            return at(
                                &triple[2],
                                "var-keyword parameter cannot have default value",
                            );
                        }
                        _ => {}
                    }
                }
            }
            None
        }
        Error::InvalidArgumentUnpackingOrder => {
            if matches!(next(), Some(K::Rpar | K::Comma)) {
                return at(right.get(1)?, "Invalid star expression");
            }
            let comma = left.last()?;
            if comma.kind() == K::Comma {
                return at(
                    comma,
                    "iterable argument unpacking follows keyword argument unpacking",
                );
            }
            None
        }
        Error::PositionalAfterKeywordArgument | Error::PositionalAfterKeywordUnpacking => {
            let msg = if matches!(error.error, Error::PositionalAfterKeywordArgument) {
                "positional argument follows keyword argument"
            } else {
                "positional argument follows keyword argument unpacking"
            };
            let after = &right[right.partition_point(|t| t.start() < error.end())..];
            if !matches!(after.first()?.kind(), K::Rpar | K::Comma) {
                return None;
            }
            // Python points to the end of the complete argument list.
            let mut depth = 0usize;
            for token in right {
                match token.kind() {
                    K::Lpar => depth += 1,
                    K::Rpar if depth == 0 => return at(token, msg),
                    K::Rpar => depth -= 1,
                    _ => {}
                }
            }
            None
        }
        Error::UnparenthesizedGeneratorExpression if stmt.first()?.kind() == K::Class => {
            at(right.iter().find(|t| t.kind() == K::For)?, "invalid syntax")
        }
        _ => None,
    }
}
