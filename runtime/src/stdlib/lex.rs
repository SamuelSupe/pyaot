//! Lex a string as data for the tokenize library. The lexer has no path
//! to lowering or code generation. Python columns count Unicode code points,
//! while the lexer reports byte ranges. Store each physical line only once.
use super::*;
use ruff_python_ast::token::TokenKind as Kind;
use ruff_python_parser::{Mode, lexer::lex};

struct Source<'a> {
    text: &'a str,
    starts: Vec<usize>,
    lines: Vec<V>,
}
impl<'a> Source<'a> {
    fn new(text: &'a str) -> Self {
        let mut starts = vec![0];
        let mut lines = vec![];
        for line in text.split_inclusive('\n') {
            starts.push(starts.last().copied().unwrap() + line.len());
            lines.push(V::str(line));
        }
        lines.push(V::str(""));
        Self {
            text,
            starts,
            lines,
        }
    }
    fn point(&self, offset: usize) -> (usize, usize) {
        let mut row = self.starts.partition_point(|i| *i <= offset) - 1;
        if row > 0 && offset == self.text.len() && !self.text.ends_with('\n') {
            row -= 1;
        }
        (row, pytext::len(&self.text[self.starts[row]..offset]))
    }
    fn event(&self, kind: i64, raw: &str, from: usize, to: usize) -> V {
        let (from, raw) = if kind == 5
            && let Some((_, tail)) = raw.rsplit_once('\n')
        {
            (to - tail.len(), tail)
        } else {
            (from, raw)
        };
        let (mut row, mut col) = self.point(from);
        let (mut last, mut end) = self.point(to);
        if (kind == 0 || kind == 6) && from == self.text.len() {
            row = self.lines.len() - 1;
            col = 0;
            last = row;
            end = 0;
        }
        if matches!(kind, 4 | 66) {
            last = row;
            end = col + pytext::len(raw).max(1);
        }
        let line = if row == last {
            self.lines[row].clone()
        } else {
            V::str(
                &self.text[self.starts[row]
                    ..self
                        .starts
                        .get(last + 1)
                        .copied()
                        .unwrap_or(self.text.len())],
            )
        };
        let point = |r: usize, c: usize| V::tuple(vec![V::int(r as i64 + 1), V::int(c as i64)]);
        V::tuple(vec![
            V::int(kind),
            V::str(raw),
            point(row, col),
            point(last, end),
            line,
        ])
    }
    fn error(&self, msg: &str, offset: usize) -> V {
        let (row, col) = self.point(offset);
        V::tuple(vec![
            V::str(msg),
            V::int(row as i64 + 1),
            V::int(col as i64 + 1),
        ])
    }
}

// Numeric values are the public token constants of the target release.
fn number(k: Kind) -> i64 {
    match k {
        Kind::EndOfFile => 0,
        Kind::Identifier => 1,
        Kind::Int | Kind::Float | Kind::Complex => 2,
        Kind::String => 3,
        Kind::Newline => 4,
        Kind::Indent => 5,
        Kind::Dedent => 6,
        Kind::FStringStart => 59,
        Kind::FStringMiddle => 60,
        Kind::FStringEnd => 61,
        Kind::TStringStart => 62,
        Kind::TStringMiddle => 63,
        Kind::TStringEnd => 64,
        Kind::Comment => 65,
        Kind::NonLogicalNewline => 66,
        Kind::Unknown => 67,
        _ if k.is_keyword() => 1,
        _ => 55,
    }
}
fn unterminated(raw: &str) -> bool {
    let value = raw.trim_start_matches(['b', 'B', 'u', 'U', 'r', 'R']);
    let Some(mark) = value.chars().next().filter(|c| matches!(c, '\'' | '"')) else {
        return false;
    };
    let triple = mark.to_string().repeat(3);
    let width = if value.starts_with(&triple) { 3 } else { 1 };
    value.len() < width * 2
        || !value.ends_with(&value[..width])
        || value.as_bytes()[..value.len() - width]
            .iter()
            .rev()
            .take_while(|&&c| c == b'\\')
            .count()
            % 2
            == 1
}
// Different consumers ask for different levels of lexical validation. In
// particular editors expect an editable token for a decimal with leading zeros.
fn numeric_error(raw: &str, rest: &str, strict: bool, unknown: bool) -> Option<(String, isize)> {
    let radix = match raw.as_bytes() {
        [b'0', b'x' | b'X', ..] => "hexadecimal",
        [b'0', b'b' | b'B', ..] => "binary",
        [b'0', b'o' | b'O', ..] => "octal",
        _ => "decimal",
    };
    if unknown && radix == "decimal" && raw.starts_with('0') && raw.len() > 1 {
        if strict {
            return Some(("leading zeros in decimal integer literals are not permitted; use an 0o prefix for octal integers".into(),-(raw.len() as isize)));
        }
    } else if (radix == "binary" || radix == "octal")
        && rest.as_bytes().first().is_some_and(u8::is_ascii_digit)
    {
        return Some((
            format!(
                "invalid digit '{}' in {radix} literal",
                rest.as_bytes()[0] as char
            ),
            0,
        ));
    } else if unknown {
        return Some((
            format!("invalid {radix} literal"),
            if rest.starts_with('_') { 0 } else { -1 },
        ));
    }
    if rest.starts_with('_') {
        return Some((format!("invalid {radix} literal"), 0));
    }
    if radix == "decimal" && matches!(rest.as_bytes(), [b'e' | b'E', b'+' | b'-', ..]) {
        return Some(("invalid decimal literal".into(), 1));
    }
    if strict && rest.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
        let word = rest
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap_or("");
        if !matches!(
            word,
            "and" | "else" | "for" | "if" | "in" | "is" | "not" | "or"
        ) {
            let radix = if raw.ends_with(['j', 'J']) {
                "imaginary"
            } else {
                radix
            };
            return Some((format!("invalid {radix} literal"), -1));
        }
    }
    None
}
pub fn tokens(args: &[V], kw: &Kw) -> Py {
    arity("tokens", args, 1, 2)?;
    no_kw("tokens", kw)?;
    let text = args[0].as_str()?;
    if text.len() >= u32::MAX as usize {
        return Err(overflow("input is too large to tokenize"));
    }
    let src = Source::new(text);
    let mut lexer = lex(text, Mode::Module);
    let mut out = vec![];
    let strict = args.get(1).is_some_and(|v| v.identical(&V::TRUE));
    // Replacement fields use the bracket stack too. Mark only actual
    // replacement fields, not dict entries or slices within their expressions.
    #[derive(Clone, Copy)]
    struct Field {
        middle: i64,
        format: bool,
    }
    let mut stack: Vec<(&str, usize, Option<Field>)> = Vec::new();
    let mut strings = Vec::new();
    let mut indentation = text
        .contains('\t')
        .then(pyaot_unicode::indentation::Indentation::default);
    let mut depth = 0usize;
    let nul = text.find('\0');
    let mut last = 0;
    loop {
        let token = lexer.next_token();
        let mut kind = number(token);
        let range = lexer.current_range();
        let (from, to) = (range.start().to_usize(), range.end().to_usize());
        let raw = &text[from..to];
        if let Some(nul) = nul
            && to >= nul
        {
            out.push(V::tuple(vec![
                V::str("source code cannot contain null bytes"),
                V::int(src.point(nul).0 as i64 + 1),
                V::int(0),
            ]));
            break;
        }
        if token == Kind::EndOfFile || kind == 67 && raw.is_empty() && !stack.is_empty() {
            if !stack.is_empty() {
                out.push(V::tuple(vec![
                    V::str("unexpected EOF in multi-line statement"),
                    V::int((src.starts.len() as i64 - 1).max(1)),
                    V::int(0),
                ]));
                break;
            }
            let blank = text
                .rsplit('\n')
                .next()
                .is_some_and(|s| s.bytes().all(|b| matches!(b, b' ' | b'\t' | 12)));
            if !text.is_empty() && !text.ends_with('\n') && (!matches!(last, 4 | 6 | 66) || blank) {
                out.push(src.event(66, "", from, to));
            }
            out.push(src.event(0, "", text.len(), text.len()));
            break;
        }
        if kind == 3 && unterminated(raw) || kind == 67 && raw.starts_with(['\'', '"']) {
            let message = if raw.starts_with("\"\"\"") || raw.starts_with("'''") {
                "EOF in multi-line string".to_owned()
            } else {
                format!(
                    "unterminated string literal (detected at line {})",
                    src.point(from).0 + 1
                )
            };
            out.push(src.error(&message, from));
            break;
        }
        if let Some(check) = &mut indentation
            && let Some(start) = check.token(text, token, from)
        {
            out.push(src.error(pyaot_unicode::indentation::TAB_ERROR, start));
            break;
        }
        if kind == 5 {
            depth += 1;
            if depth >= 100 {
                out.push(src.error("too many levels of indentation", from));
                break;
            }
        } else if kind == 6 {
            depth = depth.saturating_sub(1)
        }
        if kind == 2 || kind == 67 && raw.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            if let Some((message, delta)) = numeric_error(raw, &text[to..], strict, kind == 67) {
                out.push(src.error(&message, to.saturating_add_signed(delta).min(text.len())));
                break;
            }
            kind = 2;
        } else if kind == 67 {
            if raw.bytes().all(|b| matches!(b, b' ' | b'\t' | 12)) {
                let message = if raw.contains('\t') {
                    "inconsistent use of tabs and spaces in indentation"
                } else {
                    "unindent does not match any outer indentation level"
                };
                out.push(src.error(message, from));
                break;
            }
            if raw.starts_with('\\') {
                out.push(src.error("unexpected character after line continuation character", to));
                break;
            }
            if !raw.is_ascii() {
                if strict {
                    let c = raw.chars().next().unwrap();
                    let message = if c.is_control() || c.is_whitespace() {
                        format!("invalid non-printable character U+{:04X}", c as u32)
                    } else {
                        format!("invalid character '{c}' (U+{:04X})", c as u32)
                    };
                    out.push(src.error(&message, from));
                    break;
                }
                kind = 1;
            } else {
                kind = 55
            }
        }
        if matches!(kind, 59 | 62) {
            strings.push((stack.len(), kind + 1));
        }
        if matches!(kind, 61 | 64) {
            strings.pop();
        }
        if kind == 55 {
            match raw {
                "(" | "[" | "{" => {
                    if stack.len() >= 200 {
                        out.push(src.error("too many nested parentheses", from));
                        break;
                    }
                    let field = strings.last().and_then(|&(level, middle)| {
                        let in_spec = stack
                            .last()
                            .is_some_and(|(_, _, f)| f.is_some_and(|f| f.format));
                        (raw == "{" && (level == stack.len() || in_spec)).then_some(Field {
                            middle,
                            format: false,
                        })
                    });
                    stack.push((raw, from, field));
                }
                ":" => {
                    if let Some((_, _, Some(field))) = stack.last_mut() {
                        field.format = true
                    }
                }
                ")" | "]" | "}" => {
                    if let Some((open, pos, field)) = stack.pop() {
                        if raw == "}"
                            && let Some(Field {
                                format: true,
                                middle,
                            }) = field
                            && last != middle
                        {
                            out.push(src.event(middle, "", from, from));
                        }
                        if strict && !matches!((open, raw), ("(", ")") | ("[", "]") | ("{", "}")) {
                            let mut message = format!(
                                "closing parenthesis '{raw}' does not match opening parenthesis '{open}'"
                            );
                            let line = src.point(pos).0;
                            if line != src.point(from).0 {
                                message.push_str(&format!(" on line {}", line + 1))
                            }
                            out.push(src.error(&message, from));
                            break;
                        }
                    } else if strict {
                        out.push(src.error(&format!("unmatched '{raw}'"), from));
                        break;
                    }
                }
                _ => {}
            }
        }
        if matches!(kind, 60 | 63) {
            let mut start = from;
            let mut pos = from;
            while pos < to {
                let rest = &text[pos..to];
                if rest.starts_with("{{") || rest.starts_with("}}") {
                    out.push(src.event(kind, &text[start..pos + 1], start, pos + 1));
                    pos += 2;
                    start = pos;
                } else {
                    pos += rest.chars().next().unwrap().len_utf8();
                }
            }
            if start < to {
                out.push(src.event(kind, &text[start..to], start, to));
            }
        } else {
            out.push(src.event(kind, if kind == 6 { "" } else { raw }, from, to));
        }
        last = kind;
    }
    Ok(V::list(out))
}
