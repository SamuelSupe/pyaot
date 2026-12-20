//! Extra indentation semantics shared by the front end, ast.parse and tokenize.
//! Track only logical line starts so strings, bracket continuations and comments
//! never contribute indentation. Tabs must agree under both tab-stop widths.
use ruff_python_ast::token::{TokenKind, Tokens};
use ruff_text_size::Ranged;

pub const TAB_ERROR: &str = "inconsistent use of tabs and spaces in indentation";

pub struct Indentation {
    levels: Vec<(usize, usize)>,
    at_start: bool,
}
impl Default for Indentation {
    fn default() -> Self {
        Self {
            levels: vec![(0, 0)],
            at_start: true,
        }
    }
}
impl Indentation {
    pub fn first_error(text: &str, tokens: &Tokens) -> Option<usize> {
        if !text.contains('\t') {
            return None;
        }
        let mut check = Self::default();
        tokens
            .iter()
            .find_map(|t| check.token(text, t.kind(), t.start().to_usize()))
    }
    pub fn token(&mut self, text: &str, kind: TokenKind, offset: usize) -> Option<usize> {
        use TokenKind::{Comment, Dedent, EndOfFile, Indent, Newline, NonLogicalNewline};
        match kind {
            Newline => {
                self.at_start = true;
                return None;
            }
            Comment | NonLogicalNewline | Indent | Dedent | EndOfFile => return None,
            _ if !self.at_start => return None,
            _ => self.at_start = false,
        }
        let start = text[..offset].rfind(['\n', '\r']).map_or(0, |p| p + 1);
        let (mut normal, mut alternate) = (0usize, 0usize);
        for ch in text.as_bytes()[start..offset].iter().copied() {
            match ch {
                b' ' => {
                    normal += 1;
                    alternate += 1
                }
                b'\t' => {
                    normal = (normal / 8 + 1) * 8;
                    alternate += 1
                }
                12 => {
                    normal = 0;
                    alternate = 0
                }
                _ => return None,
            }
        }
        let (last, alt) = *self.levels.last().unwrap();
        if normal > last {
            if alternate <= alt {
                return Some(start);
            }
            self.levels.push((normal, alternate));
        } else {
            while self.levels.last().is_some_and(|(width, _)| *width > normal) {
                self.levels.pop();
            }
            // An unmatched primary width is reported by the parser as a bad dedent.
            let (width, other) = *self.levels.last().unwrap();
            if width == normal && other != alternate {
                return Some(start);
            }
        }
        None
    }
}
