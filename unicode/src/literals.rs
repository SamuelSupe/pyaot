//! Ruff decodes lone surrogate escapes as U+FFFD. Repeat the parse only
//! for affected strings and named escapes outside Ruff's Unicode database.
//! Preserve raw strings, byte strings, comments and the original byte offsets.
use crate::text;
use ruff_python_ast::token::Tokens;
use ruff_text_size::Ranged;

pub struct Original {
    pub text: String,
    offsets: Vec<(usize, usize)>,
}
impl Original {
    pub fn same_width(text: String) -> Self {
        Self {
            text,
            offsets: vec![],
        }
    }
    pub fn offset(&self, pos: usize) -> usize {
        let i = self.offsets.partition_point(|&(end, _)| end <= pos);
        if i == 0 {
            return pos;
        }
        let (new, old) = self.offsets[i - 1];
        old + (pos - new)
    }
}
pub fn rewrite(src: &mut String, tokens: &Tokens) -> Option<Original> {
    if !src.contains("\\u") && !src.contains("\\U") && !src.contains("\\N{") && !text::special(src)
    {
        return None;
    }
    let mut output = String::new();
    let mut offsets = Vec::new();
    let mut copied = 0;
    for token in tokens.iter() {
        let Some(flags) = token.string_flags() else {
            continue;
        };
        if flags.is_byte_string() {
            continue;
        }
        let mut cur = token.start().to_usize();
        let end = token.end().to_usize();
        while cur < end {
            let start = cur;
            let ch = src[cur..end].chars().next().unwrap();
            cur += ch.len_utf8();
            let cp = if ch == '\\' && !flags.is_raw_string() {
                let Some(&tag) = src.as_bytes().get(cur) else {
                    continue;
                };
                let digits = match tag {
                    b'N' if src[cur..end].starts_with("N{") => {
                        let Some((name, _)) = src[cur + 2..end].split_once('}') else {
                            continue;
                        };
                        let Some(value) = crate::lookup(name) else {
                            continue;
                        };
                        let mut chars = value.chars();
                        let Some(c) = chars.next() else { continue };
                        // Named sequences are valid for lookup(), but never in
                        // a string-literal escape. Let the parser reject them.
                        if chars.next().is_some() {
                            continue;
                        }
                        cur += name.len() + 3;
                        output.push_str(&src[copied..start]);
                        // Quotation marks, newlines and f-string braces must
                        // remain escaped until the second lexical pass.
                        use std::fmt::Write;
                        write!(output, "\\U{:08X}", c as u32).unwrap();
                        copied = cur;
                        offsets.push((output.len(), cur));
                        continue;
                    }
                    b'u' => 4,
                    b'U' => 8,
                    b'\\' => {
                        cur += 1;
                        continue;
                    }
                    _ => continue,
                };
                let to = cur + 1 + digits;
                if to > end {
                    continue;
                }
                let Some(cp) = src
                    .get(cur + 1..to)
                    .and_then(|s| u32::from_str_radix(s, 16).ok())
                else {
                    continue;
                };
                cur = to;
                cp
            } else {
                ch as u32
            };
            if !text::surrogate(cp) && !text::reserved(cp) {
                continue;
            }
            output.push_str(&src[copied..start]);
            text::push(&mut output, cp);
            copied = cur;
            offsets.push((output.len(), cur));
        }
    }
    if offsets.is_empty() {
        return None;
    }
    output.push_str(&src[copied..]);
    Some(Original {
        text: std::mem::replace(src, output),
        offsets,
    })
}

// In Ruff 0.0.25 a bare "_" before "=" in a class pattern is first
// parsed as a wildcard. Its recovery node retains the right-hand-side
// pattern and has an empty attribute. Restrict recovery to that one token
// and diagnostic. Every other malformed keyword remains a syntax error.
pub fn class_keyword_error(
    source: &str,
    range: ruff_text_size::TextRange,
    diagnostic: &impl std::fmt::Display,
) -> bool {
    source.get(range.start().to_usize()..range.end().to_usize()) == Some("_")
        && diagnostic.to_string() == "Expected an identifier for the keyword pattern"
}
pub fn pattern_attr(key: &ruff_python_ast::PatternKeyword) -> &str {
    if key.attr.as_str().is_empty() {
        "_"
    } else {
        key.attr.as_str()
    }
}

/// Lexical warnings shared by the static frontend and data-only AST parsing.
/// Keep escaped backslashes and raw strings out of the escape scanner.
pub fn syntax_warnings(source: &str, tokens: &Tokens) -> Vec<(usize, String)> {
    use ruff_python_ast::token::TokenKind as Kind;
    let mut warnings = vec![];
    for token in tokens.iter() {
        let start = token.start().to_usize();
        let end = token.end().to_usize();
        let raw = &source[start..end];
        if matches!(token.kind(), Kind::Int | Kind::Float | Kind::Complex) {
            let word = source[end..]
                .split(|ch: char| !ch.is_alphanumeric() && ch != '_')
                .next()
                .unwrap_or("");
            if matches!(
                word,
                "and" | "else" | "for" | "if" | "in" | "is" | "not" | "or"
            ) {
                let radix = match raw.as_bytes() {
                    [b'0', b'x' | b'X', ..] => "hexadecimal",
                    [b'0', b'b' | b'B', ..] => "binary",
                    [b'0', b'o' | b'O', ..] => "octal",
                    _ if token.kind() == Kind::Complex => "imaginary",
                    _ => "decimal",
                };
                warnings.push((start, format!("invalid {radix} literal")));
            }
        }
        let Some(flags) = token.string_flags() else {
            continue;
        };
        if flags.is_raw_string() {
            continue;
        }
        let mut iter = raw.char_indices().peekable();
        while let Some((offset, ch)) = iter.next() {
            if ch != '\\' {
                continue;
            }
            let Some((_, tag)) = iter.next() else { break };
            let mut seq = format!("\\{tag}");
            let mut kind = "";
            match tag {
                '0'..='7' => {
                    for _ in 0..2 {
                        if let Some((_, next)) = iter.next_if(|(_, ch)| matches!(ch, '0'..='7')) {
                            seq.push(next)
                        }
                    }
                    if u16::from_str_radix(&seq[1..], 8).unwrap_or(0) <= 255 {
                        continue;
                    }
                    kind = "octal ";
                }
                '\\' | '\'' | '"' | 'a' | 'b' | 'f' | 'n' | 'r' | 't' | 'v' | 'x' | '\r' | '\n' => {
                    continue;
                }
                'u' | 'U' | 'N' if !flags.is_byte_string() => continue,
                c if !c.is_ascii() => continue,
                _ => {}
            }
            warnings.push((start+offset,format!(r#""{seq}" is an invalid {kind}escape sequence. Such sequences will not work in the future. Did you mean "\{seq}"? A raw string is also an option."#)));
            break;
        }
    }
    warnings
}
