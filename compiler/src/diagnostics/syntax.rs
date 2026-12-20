//! Map token-recovery sites to the construct that actually caused an error.
//! Use lexer ranges so brackets or words inside strings are never inspected.
mod arguments;
mod expressions;
mod literals;
mod targets;

use ruff_python_ast::token::{Token, TokenKind as K, Tokens};
use ruff_python_parser::{
    InterpolatedStringErrorType as Interpolation, LexicalErrorType as Lex, ParseError,
    ParseErrorType as Error,
};
use ruff_text_size::Ranged;

type Site = Option<(usize, String)>;

fn unmatched(source: &str, tokens: &Tokens) -> Site {
    let mut stack = vec![];
    for t in tokens.iter() {
        let expected = match t.kind() {
            K::Lpar => Some(K::Rpar),
            K::Lsqb => Some(K::Rsqb),
            K::Lbrace => Some(K::Rbrace),
            _ => None,
        };
        if let Some(end) = expected {
            stack.push((t, end))
        } else if matches!(t.kind(), K::Rpar | K::Rsqb | K::Rbrace)
            && let Some((open, end)) = stack.pop()
            && end != t.kind()
        {
            return Some((
                t.start().to_usize(),
                format!(
                    "closing parenthesis '{}' does not match opening parenthesis '{}'",
                    &source[t.range()],
                    &source[open.range()]
                ),
            ));
        }
    }
    if let Some((open, _)) = stack.last() {
        return Some((
            open.start().to_usize(),
            format!("'{}' was never closed", &source[open.range()]),
        ));
    }

    None
}

fn at(token: &Token, message: impl Into<String>) -> Site {
    Some((token.start().to_usize(), message.into()))
}

// Find a separator while walking backwards over complete subexpressions.
fn boundary(tokens: &[Token], stop: impl Fn(K) -> bool) -> Option<usize> {
    let mut depth = 0usize;
    for (i, token) in tokens.iter().enumerate().rev() {
        let kind = token.kind();
        match kind {
            K::Rpar | K::Rsqb | K::Rbrace => depth += 1,
            K::Lpar | K::Lsqb | K::Lbrace if depth != 0 => depth -= 1,
            K::Lpar | K::Lsqb | K::Lbrace => return Some(i),
            _ if depth == 0 && stop(kind) => return Some(i),
            _ => {}
        }
    }
    None
}

pub(super) fn refine(source: &str, error: &ParseError, tokens: &Tokens) -> Option<(usize, String)> {
    let start = error.start().to_usize();
    let prefix = source.get(..start)?;
    if let Some(site) = literals::refine(error, tokens) {
        return Some(site);
    }
    // Keep both sides of a recovery point on the same logical statement.
    // Non-logical newlines inside brackets do not split a statement.
    let split = tokens.partition_point(|t| t.start() < error.start());
    let begin = tokens[..split]
        .iter()
        .rposition(|t| matches!(t.kind(), K::Newline | K::Semi))
        .map_or(0, |i| i + 1);
    let stmt: Vec<Token> = tokens[begin..]
        .iter()
        .copied()
        .take_while(|t| !matches!(t.kind(), K::Newline | K::Semi))
        .filter(|t| !t.kind().is_trivia() && !matches!(t.kind(), K::Indent | K::Dedent))
        .collect();
    let index = stmt.partition_point(|t| t.start() < error.start());
    if let Some(site) = targets::refine(&stmt, index, error) {
        return Some(site);
    }
    if let Some(site) =
        arguments::refine(&stmt, index, error).or_else(|| expressions::refine(&stmt, index, error))
    {
        return Some(site);
    }
    let before = || tokens.iter().rev().filter(|t| t.start() < error.start());
    match &error.error {
        Error::OtherError(s)
            if s == "Expected a statement"
                && stmt.get(index).is_some_and(|t| {
                    matches!(t.kind(), K::Except | K::Else | K::Elif | K::Finally)
                }) =>
        {
            return Some((start, "invalid syntax".into()));
        }
        Error::SimpleStatementsOnSameLine => {
            let prior = before().next()?;
            let word = &source[prior.range()];
            if prior.end() == error.start()
                && source[start..].starts_with(['\'', '"'])
                && word.bytes().all(|b| b"urftbURFTB".contains(&b))
            {
                let p = word.to_ascii_lowercase();
                for (a, b) in [
                    ('u', 'r'),
                    ('u', 'b'),
                    ('u', 'f'),
                    ('u', 't'),
                    ('b', 'f'),
                    ('b', 't'),
                    ('f', 't'),
                ] {
                    if p.contains(a) && p.contains(b) {
                        return Some((
                            prior.start().to_usize(),
                            format!("'{a}' and '{b}' prefixes are incompatible"),
                        ));
                    }
                }
            }
            if word == "case" && source[start..].lines().next()?.contains(':') {
                let mut offset = prior.start().to_usize();
                // A nested case suite is diagnosed at the inner statement.
                if let Some((line, next)) = source[offset..].split_once('\n')
                    && line.trim_end().ends_with(':')
                    && next.trim_start().starts_with("case ")
                {
                    offset = source.len() - next.trim_start().len()
                }
                return Some((
                    offset,
                    "case statement must be inside match statement".into(),
                ));
            }
            if source[start..].starts_with("from ") {
                let import = before()
                    .take_while(|t| t.kind() != K::Newline)
                    .find(|t| t.kind() == K::Import)?;
                return Some((
                    import.start().to_usize(),
                    "Did you mean to use 'from ... import ...' instead?".into(),
                ));
            }
        }
        Error::OtherError(s) if s.starts_with("Exception missing in `raise`") => {
            let keyword = before().find(|v| v.kind() == K::Raise)?;
            return Some((
                keyword.start().to_usize(),
                "did you forget an expression between 'raise' and 'from'?".into(),
            ));
        }
        Error::OtherError(s) if s.starts_with("Expected `except` or `finally`") => {
            let index = if source[start..].trim().is_empty() {
                prefix.trim_end().len()
            } else {
                start
            };
            return Some((index, "expected 'except' or 'finally' block".into()));
        }
        Error::OtherError(s) if s.starts_with("Expected an indented block") => {
            let next = start + source[start..].find('\n')? + 1;
            if !source[next..].trim().is_empty() && source[start..next].trim().is_empty() {
                return Some((next, s.clone()));
            }
        }
        Error::Lexical(Lex::LineContinuationError) => {
            let offset = if source[start..].starts_with('\\') {
                start + 1
            } else {
                start
            };
            return Some((
                offset,
                "unexpected character after line continuation character".into(),
            ));
        }
        Error::Lexical(Lex::Eof) => {
            if source[start..].starts_with('\\') {
                return Some((start + 1, "unexpected EOF while parsing".into()));
            }
            return unmatched(source, tokens);
        }
        Error::Lexical(Lex::IndentationError) => {
            let line = source[start..].split(['\r', '\n']).next()?;
            return Some((
                start + line.len(),
                "unindent does not match any outer indentation level".into(),
            ));
        }
        Error::OtherError(s) if s == "Positional patterns cannot follow keyword patterns" => {
            return unmatched(source, tokens);
        }
        Error::ExpectedToken {
            expected: K::Comma,
            found: K::Identifier | K::Int | K::Float | K::String,
        } => {
            // Missing delimiters may cause a following line to be parsed as
            // another argument. Report the unmatched delimiter first.
            if let Some(site) = unmatched(source, tokens) {
                return Some(site);
            }
            let prior =
                before().find(|t| !matches!(t.kind(), K::Comment | K::NonLogicalNewline))?;
            if matches!(prior.kind(), K::Identifier | K::Int | K::String | K::Float) {
                return Some((
                    prior.start().to_usize(),
                    "invalid syntax. Perhaps you forgot a comma?".into(),
                ));
            }
        }
        _ => {}
    }
    None
}
