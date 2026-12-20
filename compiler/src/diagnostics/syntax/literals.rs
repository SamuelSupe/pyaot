//! Some interpolated string diagnostics can originate in either the
//! tokenizer or the parser, depending on where the input ends.
use super::{Error, Interpolation, K, Lex, ParseError, Ranged, Site, Tokens, at};

pub(super) fn refine(error: &ParseError, tokens: &Tokens) -> Site {
    let before = || tokens.iter().rev().filter(|t| t.start() < error.start());
    match &error.error {
        Error::Lexical(
            Lex::MissingUnicodeLbrace | Lex::MissingUnicodeRbrace | Lex::UnicodeError,
        ) => {
            let token = before().find(|t| {
                matches!(
                    t.kind(),
                    K::String
                        | K::FStringStart
                        | K::TStringStart
                        | K::FStringMiddle
                        | K::TStringMiddle
                )
            })?;
            let pos = if matches!(token.kind(), K::FStringStart | K::TStringStart) {
                token.end()
            } else {
                token.start()
            };
            return Some((pos.to_usize(), error.error.to_string()));
        }
        Error::FStringError(which)
        | Error::TStringError(which)
        | Error::Lexical(Lex::FStringError(which) | Lex::TStringError(which))
            if matches!(
                which,
                Interpolation::UnterminatedString | Interpolation::UnterminatedTripleQuotedString
            ) =>
        {
            let mut unmatched = vec![];
            for t in tokens.iter().take_while(|t| t.start() <= error.start()) {
                match t.kind() {
                    K::FStringStart | K::TStringStart | K::Lbrace => unmatched.push(t),
                    K::FStringEnd | K::TStringEnd | K::Rbrace => {
                        unmatched.pop();
                    }
                    _ => {}
                }
            }
            if let Some(t) = unmatched.last() {
                return Some((
                    t.start().to_usize(),
                    if t.kind() == K::Lbrace {
                        "'{' was never closed".into()
                    } else {
                        error.error.to_string()
                    },
                ));
            }
        }

        Error::Lexical(Lex::InvalidByteLiteral) => {
            let literal = before().find(|t| t.kind() == K::String && t.end() >= error.end())?;
            return at(literal, "bytes can only contain ASCII literal characters");
        }
        Error::OtherError(s) if s == "Bytes literal cannot be mixed with non-bytes literals" => {
            return Some((
                error.end().to_usize(),
                "cannot mix bytes and nonbytes literals".into(),
            ));
        }
        Error::Lexical(
            Lex::FStringError(Interpolation::NewlineInFormatSpec)
            | Lex::TStringError(Interpolation::NewlineInFormatSpec),
        ) => return Some((error.end().to_usize(), error.error.to_string())),
        Error::FStringError(Interpolation::ConversionFlagNotImmediatelyAfterExclamation)
        | Error::TStringError(Interpolation::ConversionFlagNotImmediatelyAfterExclamation) => {
            let bang = before().find(|t| t.kind() == K::Exclamation)?;
            return at(bang, error.error.to_string());
        }
        Error::FStringError(Interpolation::UnclosedLbrace)
        | Error::TStringError(Interpolation::UnclosedLbrace) => {
            let prior = before().next()?;
            let bad = tokens.iter().find(|t| t.start() == error.start())?;
            if matches!(prior.kind(), K::Int | K::Float | K::Identifier)
                && matches!(bad.kind(), K::Int | K::Float | K::Identifier)
            {
                return at(prior, "invalid syntax. Perhaps you forgot a comma?");
            }
        }
        Error::ExpectedExpression => {
            let prefix = before().find(|t| {
                matches!(
                    t.kind(),
                    K::FStringStart | K::TStringStart | K::FStringEnd | K::TStringEnd | K::Newline
                )
            })?;
            let kind = match prefix.kind() {
                K::FStringStart => "f-string",
                K::TStringStart => "t-string",
                _ => return None,
            };
            let mut expr = before().take_while(|t| t.start() > prefix.start());
            let prior = expr.next()?;
            match prior.kind() {
                K::Colon
                    if tokens.iter().any(|t| {
                        t.start() == error.start()
                            && matches!(t.kind(), K::FStringMiddle | K::TStringMiddle)
                    }) =>
                {
                    let lambda = expr
                        .take_while(|t| t.kind() != K::Lbrace)
                        .find(|t| t.kind() == K::Lambda)?;
                    return at(
                        lambda,
                        format!("{kind}: lambda expressions are not allowed without parentheses"),
                    );
                }
                K::Lbrace | K::Plus | K::Minus if expr.next()?.kind() == K::Lbrace => {
                    return at(
                        prior,
                        format!("{kind}: expecting a valid expression after '{{'"),
                    );
                }
                _ => {}
            }
        }
        _ => {}
    }
    None
}
