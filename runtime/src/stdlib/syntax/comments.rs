//! Data-only typing syntax. Use token boundaries to avoid treating a '#' in
//! a default argument, an earlier argument, or a later statement as a comment.
use super::*;
use ast::token::{Token, TokenKind as K};

fn comment<'a>(source: &'a str, t: &Token) -> Option<&'a str> {
    if t.kind() != K::Comment {
        return None;
    }
    source[t.range()]
        .strip_prefix('#')?
        .trim_start_matches([' ', '\t'])
        .strip_prefix("type:")
        .map(|value| value.trim_start_matches([' ', '\t']))
}

fn ignore(value: &str) -> Option<&str> {
    let suffix = value.strip_prefix("ignore")?;
    if suffix
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || !c.is_ascii())
    {
        return None;
    }
    Some(suffix)
}

impl Tree<'_> {
    fn claim(&self, t: &Token) -> Option<V> {
        let value = comment(self.text, t)?;
        if ignore(value).is_some() {
            return None;
        }
        self.consumed.borrow_mut().insert(t.start());
        Some(V::str(value))
    }
    pub(super) fn trailing(&self, after: TextSize, allow_comma: bool) -> V {
        if !self.comments {
            return V::NONE;
        }
        let tokens = self.tokens.after(after);
        let skip = allow_comma && tokens.first().is_some_and(|t| t.kind() == K::Comma);
        tokens
            .get(usize::from(skip))
            .and_then(|t| self.claim(t))
            .unwrap_or_default()
    }
    pub(super) fn header_comment(&self, start: TextSize, body: &[ast::Stmt], function: bool) -> Py {
        if !self.comments {
            return ok();
        }
        let Some(stmt) = body.first() else {
            return ok();
        };
        let header = self.tokens.in_range(TextRange::new(start, stmt.start()));
        let Some(colon) = header.iter().rposition(|t| t.kind() == K::Colon) else {
            return ok();
        };
        let mut result = None;
        for t in &header[colon + 1..] {
            if !function && t.kind() != K::Comment {
                break;
            }
            if let Some(v) = self.claim(t) {
                if result.is_some() {
                    return Err(syntax_error(
                        "Cannot have two type comments on def",
                        self.filename,
                        self.text,
                        t.start().to_usize(),
                    ));
                }
                result = Some(v);
            }
        }
        Ok(result.unwrap_or_default())
    }
    pub(super) fn type_ignores(&self) -> Py {
        if !self.comments {
            return Ok(empty());
        }
        let mut ignores = vec![];
        for token in self.tokens.iter() {
            let Some(value) = comment(self.text, token) else {
                continue;
            };
            if let Some(suffix) = ignore(value) {
                let prefix = self.text[..token.start().to_usize()]
                    .rsplit('\n')
                    .next()
                    .unwrap_or("");
                let label = if prefix.trim().is_empty() {
                    format!("{suffix}\n")
                } else {
                    suffix.to_string()
                };
                ignores.push(self.plain(
                    "TypeIgnore",
                    [V::int(self.point(token.start()).0), V::str(label)],
                )?);
            } else if !self.consumed.borrow().contains(&token.start()) {
                return Err(syntax_error(
                    "invalid syntax",
                    self.filename,
                    self.text,
                    token.start().to_usize(),
                ));
            }
        }
        Ok(V::list(ignores))
    }
}

// In func_type mode, * and ** introduce argument types but are not Starred
// nodes. Mask only those prefixes at the outermost level. Replacing the
// delimiters in place gives the normal expression parser byte-accurate spans.
pub(super) fn signature(raw: &str, filename: &V) -> Py<String> {
    let parsed = parse_unchecked(raw, ParseOptions::from(Mode::Module));
    let mut rewritten = raw.to_owned();
    let mut depth = 0usize;
    enum Part {
        Open,
        Arguments,
        Arrow,
        Result,
    }
    let mut part = Part::Open;
    let mut argument_start = true;
    let mut need_type = false;
    let mut nonempty = false;
    let mut star = false;
    let mut double = false;
    for t in parsed.tokens().iter() {
        use K::*;
        let kind = t.kind();
        if matches!(kind, Comment | NonLogicalNewline | Newline | EndOfFile) {
            continue;
        }
        let invalid = || syntax_error("invalid syntax", filename, raw, t.start().to_usize());
        let range = t.start().to_usize()..t.end().to_usize();
        if matches!(part, Part::Open) {
            if kind != Lpar {
                return Err(invalid());
            }
            rewritten.replace_range(range, "[");
            depth = 1;
            part = Part::Arguments;
            continue;
        }
        if matches!(part, Part::Arrow) {
            if kind != Rarrow {
                return Err(invalid());
            }
            rewritten.replace_range(range, ", ");
            part = Part::Result;
            continue;
        }
        if matches!(part, Part::Result) {
            match kind {
                Comma | Semi if depth == 0 => return Err(invalid()),
                Lpar | Lsqb | Lbrace => depth += 1,
                Rpar | Rsqb | Rbrace => depth = depth.saturating_sub(1),
                _ => {}
            }
            continue;
        }
        if depth == 1 {
            if need_type && matches!(kind, Comma | Rpar | Star | DoubleStar) {
                return Err(invalid());
            }
            need_type = false;
            if kind == Rpar {
                if argument_start && nonempty {
                    return Err(invalid());
                }
                rewritten.replace_range(range, "]");
                part = Part::Arrow;
                depth = 0;
                continue;
            }
            nonempty = true;
            if kind == Comma {
                if double || argument_start {
                    return Err(invalid());
                }
                argument_start = true;
                continue;
            }
            if argument_start {
                if kind == Star || kind == DoubleStar {
                    if kind == Star && star {
                        return Err(invalid());
                    }
                    if kind == Star {
                        star = true;
                        rewritten.replace_range(range, " ");
                    } else {
                        double = true;
                        rewritten.replace_range(range, "  ");
                    }
                    argument_start = false;
                    need_type = true;
                    continue;
                }
                if star {
                    return Err(invalid());
                }
                argument_start = false;
            }
        }
        match kind {
            Lpar | Lsqb | Lbrace => depth += 1,
            Rpar | Rsqb | Rbrace => {
                if depth <= 1 {
                    return Err(invalid());
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    if !matches!(part, Part::Result) {
        return Err(syntax_error("invalid syntax", filename, raw, 0));
    }
    Ok(rewritten)
}

pub(super) fn check_version(
    source: &str,
    file: &V,
    tokens: &ast::token::Tokens,
    minor: u8,
) -> Py<()> {
    if minor >= 6 {
        return Ok(());
    }
    let mut previous = None;
    let mut depth = 0usize;
    for t in tokens.iter() {
        use K::{Async, At, AtEqual, Await, Complex, Dedent, Float, For, Indent, Int, Newline};
        let kind = t.kind();
        if kind.is_trivia() {
            continue;
        }
        match kind {
            K::Lpar | K::Lsqb | K::Lbrace => depth += 1,
            K::Rpar | K::Rsqb | K::Rbrace => depth = depth.saturating_sub(1),
            _ => {}
        }
        let error = match kind {
            Async | Await if minor < 5 => {
                Some("Async functions are only supported in Python 3.5 and greater")
            }
            For if previous == Some(Async) && depth > 0 => {
                Some("Async comprehensions are only supported in Python 3.6 and greater")
            }
            At | AtEqual
                if minor < 5 && !matches!(previous, None | Some(Newline | Indent | Dedent)) =>
            {
                Some("The '@' operator is only supported in Python 3.5 and greater")
            }
            Int | Float | Complex if source[t.range()].contains('_') => {
                Some("Underscores in numeric literals are only supported in Python 3.6 and greater")
            }
            _ => None,
        };
        if let Some(msg) = error {
            return Err(syntax_error(msg, file, source, t.start().to_usize()));
        }
        previous = Some(kind);
    }
    Ok(())
}
