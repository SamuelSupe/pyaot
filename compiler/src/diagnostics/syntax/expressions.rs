//! Recover the start of the offending expression, skipping balanced operands.
use super::{Error, K, ParseError, Ranged, Site, Token, at, boundary};

pub(super) fn refine(stmt: &[Token], index: usize, error: &ParseError) -> Site {
    let (left, right) = stmt.split_at(index);
    let prior = || left.last().map(Token::kind);
    let found = || right.first().map(Token::kind);
    match &error.error {
        Error::ExpectedExpression => match prior()? {
            K::From if left.iter().any(|t| t.kind() == K::Raise) => {
                at(left.last()?, "did you forget an expression after 'from'?")
            }
            K::Colon if found() == Some(K::Rbrace) => at(
                left.last()?,
                "expression expected after dictionary key and ':'",
            ),
            K::Less if found() == Some(K::Greater) && left.last()?.end() == error.start() => at(
                left.last()?,
                "invalid syntax. Maybe you meant '!=' instead of '<>'?",
            ),
            _ => None,
        },
        Error::ExpectedToken {
            expected: K::Else,
            found: K::Newline | K::Comma | K::Rpar | K::Rbrace | K::Rsqb,
        } => {
            let keyword = boundary(left, |k| k == K::If)?;
            if left[keyword].kind() != K::If {
                return None;
            }
            let body = &left[..keyword];
            let begin = boundary(body, |k| {
                matches!(
                    k,
                    K::Equal | K::Comma | K::Colon | K::Return | K::Yield | K::Else | K::Assert
                )
            })
            .map_or(0, |i| i + 1);
            at(body.get(begin)?, "expected 'else' after 'if' expression")
        }
        Error::ExpectedToken {
            expected: K::Rsqb | K::Rbrace,
            found: K::For,
        } => {
            let start = boundary(left, |_| false)? + 1;
            if boundary(&left[start..], |k| k == K::Comma).is_some() {
                return at(
                    left.get(start)?,
                    "did you forget parentheses around the comprehension target?",
                );
            }
            None
        }
        Error::InvalidAssignmentTarget => {
            let for_pos = boundary(left, |k| matches!(k, K::For | K::In))?;
            if left[for_pos].kind() != K::For {
                return None;
            }
            let end = right.partition_point(|t| t.start() < error.end());
            let invalid = &right[..end];
            let i = boundary(invalid, |k| {
                matches!(
                    k,
                    K::If
                        | K::Less
                        | K::Greater
                        | K::EqEqual
                        | K::NotEqual
                        | K::LessEqual
                        | K::GreaterEqual
                )
            })?;
            at(
                &invalid[i],
                if invalid[i].kind() == K::If {
                    "'in' expected after for-loop variables"
                } else {
                    "invalid syntax"
                },
            )
        }
        Error::InvalidStarredExpressionUsage if found() == Some(K::Star) => {
            let colon = right
                .iter()
                .find(|t| t.start() == error.end() && t.kind() == K::Colon)?;
            at(
                colon,
                if right
                    .get(1)
                    .is_some_and(|t| matches!(t.kind(), K::Colon | K::Lpar))
                {
                    "Invalid star expression"
                } else {
                    "invalid syntax"
                },
            )
        }
        Error::UnparenthesizedTupleExpression if prior() == Some(K::Raise) => {
            let tuple = &right[..right.partition_point(|t| t.start() < error.end())];
            let comma = tuple.iter().find(|t| t.kind() == K::Comma)?;
            at(comma, "invalid syntax")
        }
        Error::ExpectedToken {
            expected: K::Colon,
            found: K::Rbrace,
        } => {
            let sep = boundary(left, |k| k == K::Comma)?;
            if !matches!(left[sep].kind(), K::Comma | K::Lbrace) {
                return None;
            }
            let key = sep + 1;
            at(left.get(key)?, "':' expected after dictionary key")
        }
        Error::ExpectedToken {
            expected: K::Comma,
            found,
        } if found.as_augmented_assign_operator().is_some()
            && left.iter().any(|t| t.kind() == K::Comma) =>
        {
            at(
                left.first()?,
                "'tuple' is an illegal expression for augmented assignment",
            )
        }
        Error::ExpectedToken {
            found: K::Equal, ..
        }
        | Error::OtherError(_)
            if matches!(found(), Some(K::Equal | K::ColonEqual)) =>
        {
            assignment(left, found()?)
        }
        Error::ExpectedToken {
            expected: K::Rpar,
            found: K::Identifier,
        } if prior() == Some(K::Identifier) => {
            at(left.last()?, "invalid syntax. Perhaps you forgot a comma?")
        }
        Error::ExpectedToken {
            expected: K::Comma,
            found: K::Identifier,
        } if left.first()?.kind() == K::With && !left.iter().any(|t| t.kind() == K::Lpar) => {
            at(right.first()?, "invalid syntax")
        }
        _ => None,
    }
}

fn assignment(left: &[Token], op: K) -> Site {
    let boundary = boundary(left, |k| {
        matches!(k, K::If | K::Elif | K::While | K::Assert | K::Comma)
    })?;
    let lhs = &left[boundary + 1..];
    let mut start = lhs.first()?;
    let context = left[boundary].kind();
    if op == K::ColonEqual {
        if left.first()?.kind() != K::Assert {
            return None;
        }
        return at(
            start,
            "cannot use named expression without parentheses here",
        );
    }
    let what = match start.kind() {
        K::DoubleStar => return at(start, "cannot assign to keyword argument unpacking"),
        K::Lpar if lhs.get(1)?.kind() == K::Yield => {
            start = &lhs[1];
            "yield expression"
        }
        K::Int | K::Float | K::String | K::Complex => "literal",
        K::Identifier if lhs.last()?.kind() == K::Rsqb => "subscript",
        K::Identifier if lhs.len() >= 3 && lhs[lhs.len() - 2].kind() == K::Dot => "attribute",
        K::Identifier
            if lhs.len() == 1
                && (context == K::Assert
                    || (context == K::Comma && left.first()?.kind() == K::Assert)) =>
        {
            "name"
        }
        K::Identifier if lhs.len() == 1 => {
            return at(
                start,
                "invalid syntax. Maybe you meant '==' or ':=' instead of '='?",
            );
        }
        _ => return None,
    };
    at(
        start,
        format!("cannot assign to {what} here. Maybe you meant '==' instead of '='?"),
    )
}
