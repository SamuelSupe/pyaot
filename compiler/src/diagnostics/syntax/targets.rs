//! Invalid bindings after "as" are reported against the target, not the
//! following lookup or call. A "with" statement allows more complex targets.
use super::{Error, K, ParseError, Ranged, Site, Token, at};

pub(super) fn refine(stmt: &[Token], index: usize, error: &ParseError) -> Site {
    let context = stmt.first()?.kind();
    if !matches!(context, K::Except | K::From | K::Import | K::Case) {
        return None;
    }
    if matches!(&error.error, Error::OtherError(m) if m=="Trailing comma not allowed")
        && matches!(context, K::From | K::Import)
    {
        return Some((
            error.end().to_usize(),
            "trailing comma not allowed without surrounding parentheses".into(),
        ));
    }
    let alias = match &error.error {
        Error::OtherError(m) if m == "Invalid value for a class pattern" && context == K::Case => {
            index
                + stmt[index..]
                    .iter()
                    .take_while(|t| t.start() < error.end())
                    .position(|t| t.kind() == K::As)?
        }
        Error::OtherError(m) if m == "Expected an identifier" && context == K::Case => {
            if index > 0 && stmt[index - 1].kind() == K::As && stmt.get(index)?.kind() == K::Lpar {
                if stmt[index + 1..]
                    .iter()
                    .take_while(|t| t.kind() != K::Rpar)
                    .any(|t| t.kind() == K::Comma)
                {
                    return at(&stmt[index], "cannot use tuple as pattern target");
                }
                return at(
                    stmt.get(index + 1)?,
                    "cannot use expression as pattern target",
                );
            }
            return None;
        }
        Error::ExpectedToken { .. } | Error::SimpleStatementsOnSameLine => index.checked_sub(2)?,
        _ => return None,
    };
    let name = stmt.get(alias + 1)?;
    if stmt[alias].kind() != K::As || name.kind() != K::Identifier {
        return None;
    }
    let what = match stmt.get(alias + 2)?.kind() {
        K::Dot => "attribute",
        K::Lsqb => "subscript",
        K::Lpar => "function call",
        _ => return None,
    };
    let msg = match context {
        K::Except => format!("cannot use except statement with {what}"),
        K::Case => format!("cannot use {what} as pattern target"),
        _ => format!("cannot use {what} as import target"),
    };
    at(name, msg)
}
