mod dynamic;
mod syntax;
pub(crate) use dynamic::Blockers;
use serde_json::{Value, json};

/// A '[' can be an ordinary part of a filename. Only stable diagnostic
/// identifiers delimit the location and message.
pub fn located(message: &str) -> Value {
    let marker = message.as_bytes().windows(6).position(|b| {
        b[0] == b'['
            && b[5] == b']'
            && matches!(b[1], b'E' | b'W')
            && b[2..5].iter().all(u8::is_ascii_digit)
    });
    let (head, code, detail) = if let Some(i) = marker {
        (&message[..i], &message[i + 1..i + 5], &message[i + 6..])
    } else {
        ("", "E900", message)
    };
    let (origin, location) = head.trim().rsplit_once(": ").unwrap_or(("", head.trim()));
    let mut fields = location.rsplitn(3, ':');
    let column = fields.next().and_then(|x| x.parse::<u32>().ok());
    let line = fields.next().and_then(|x| x.parse::<u32>().ok());
    let file = fields.next().filter(|_| column.is_some() && line.is_some());
    let chain = origin
        .strip_prefix("import chain ")
        .map(|s| s.split(" -> ").collect::<Vec<_>>());
    json!({"code":code,"severity":if code.starts_with('W'){"warning"}else{"error"},
        "file":file,"line":line,"column":column,"message":detail.trim_start_matches([' ',':']),"context":message,
        "import_chain":chain})
}
pub fn failed(e: &anyhow::Error) -> Value {
    if let Some(blockers) = e.downcast_ref::<Blockers>() {
        return blockers.report();
    }
    let s = format!("{e:#}");
    if let Some(check) = e.downcast_ref::<crate::project::DependencyCheck>() {
        let diagnostics: Vec<_> = check.errors.iter().map(|d| located(d)).collect();
        return json!({"format":1,"status":"failed","diagnostic":s,
                      "diagnostics":diagnostics,"dependency_check":check});
    }
    json!({"format":1,"status":"failed","diagnostic":s,"diagnostics":[located(&s)]})
}

// A parser error can point at a recovery token. Select the token Python marks
// for diagnostics without changing the accepted grammar or the parsed tree.
pub fn parse_site(
    source: &str,
    error: &ruff_python_parser::ParseError,
    tokens: &ruff_python_ast::token::Tokens,
) -> (usize, String) {
    if let Some(v) = syntax::refine(source, error, tokens) {
        return v;
    }
    use ruff_python_ast::token::TokenKind as Kind;
    use ruff_python_parser::ParseErrorType as Error;
    use ruff_text_size::Ranged;
    let start = error.start().to_usize();
    let next = || {
        tokens
            .iter()
            .find(|t| t.start() > error.start())
            .map_or(start, |t| t.start().to_usize())
    };
    let previous = |kind| {
        tokens
            .iter()
            .rev()
            .find(|t| t.start() < error.start() && t.kind() == kind)
    };
    match &error.error {
        Error::UnexpectedIndentation => (
            error.end().to_usize().saturating_sub(1).max(start),
            "unexpected indent".into(),
        ),
        Error::OtherError(s) if s == "Pattern cannot follow a double star pattern" => {
            let loc = previous(Kind::DoubleStar)
                .and_then(|star| tokens.iter().find(|t| t.start() >= star.end()));
            (loc.map_or(start,|v|v.start().to_usize()),"double star pattern must be the last (right-most) subpattern in the mapping pattern".into())
        }
        Error::ExpectedToken {
            expected: Kind::Rbrace,
            found: Kind::FStringStart | Kind::TStringStart,
        } if previous(Kind::Lbrace).is_some_and(|brace| {
            tokens
                .iter()
                .rev()
                .find(|v| v.start() < brace.start())
                .is_some_and(|v| v.kind() == Kind::Case)
        }) =>
        {
            (
                previous(Kind::Lbrace).unwrap().start().to_usize(),
                "mapping pattern keys may only match literals and attribute lookups".into(),
            )
        }
        Error::InvalidStarPatternUsage => (error.end().to_usize(), "invalid syntax".into()),
        Error::ExpectedRealNumber => {
            let mut before = tokens.iter().rev().filter(|t| t.start() < error.start());
            if matches!(
                before.next().map(|t| t.kind()),
                Some(Kind::Plus | Kind::Minus)
            ) && matches!(
                before.next().map(|t| t.kind()),
                Some(Kind::Int | Kind::Float)
            ) {
                (next(), "invalid syntax".into())
            } else {
                (start, "real number required in complex literal".into())
            }
        }
        Error::OtherError(s) if s == "Expected a numeric literal after unary operator" => {
            (next(), "invalid syntax".into())
        }
        _ => (start, error.error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn location_with_punctuation() {
        let v = located("import chain __main__ -> pkg: a[3]:b.py:21:19 [E101] invalid");
        assert_eq!(v["file"], "a[3]:b.py");
        assert_eq!(v["line"], 21);
        assert_eq!(v["column"], 19);
        assert_eq!(v["import_chain"], json!(["__main__", "pkg"]));
        assert_eq!(v["message"], "invalid");
        assert_eq!(located("[E205] missing")["line"], Value::Null);
    }
}
