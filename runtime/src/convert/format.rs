//! Python's format specification mini-language. Padding is measured in
//! Unicode scalar values. A sign and base prefix occupy their own field.
use super::*;
type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;
pub(super) fn read_size(it: &mut Chars<'_>) -> Py<usize> {
    let mut x = 0;
    while let Some(c) = it.next_if(char::is_ascii_digit) {
        x = x * 10 + (c as u8 - b'0') as usize;
        if x > 10_000_000 {
            return Err(value_error("format width too large"));
        }
    }
    Ok(x)
}
#[derive(Debug, Copy, Clone)]
struct Spec {
    fill: char,
    align: Option<char>,
    sign: Option<char>,
    normalize: bool,
    alt: bool,
    width: usize,
    group: Option<char>,
    precision: Option<usize>,
    fraction: Option<char>,
    code: char,
}

fn take(it: &mut Chars<'_>, choices: &str) -> Option<char> {
    it.next_if(|c| choices.contains(*c))
}
fn grouping(it: &mut Chars<'_>) -> Py<Option<char>> {
    let group = take(it, ",_");
    if let Some(separator) = group
        && let Some(next) = take(it, ",_")
    {
        if next == separator {
            return Err(value_error(format!(
                "Cannot specify '{separator}' with '{separator}'."
            )));
        }
        return Err(value_error("Cannot specify both ',' and '_'."));
    }
    Ok(group)
}
impl Spec {
    fn parse(spec: &str, kind: &str) -> Py<Self> {
        let numeric = kind != "str";
        let mut it = spec.chars().peekable();
        let explicit_fill = it.clone().nth(1).is_some_and(|c| "<>=^".contains(c));
        let mut fill = if explicit_fill {
            it.next().unwrap()
        } else {
            ' '
        };
        let mut align = take(&mut it, "<>=^");
        let sign = take(&mut it, "+- ");
        let normalize = it.next_if_eq(&'z').is_some();
        let alt = it.next_if_eq(&'#').is_some();
        if it.next_if_eq(&'0').is_some() && !explicit_fill {
            fill = '0';
            if align.is_none() && numeric {
                align = Some('=')
            }
        }
        let width = read_size(&mut it)?;
        let group = grouping(&mut it)?;
        let mut fraction = None;
        let precision = if it.next_if_eq(&'.').is_some() {
            let precision = if it.peek().is_some_and(char::is_ascii_digit) {
                Some(read_size(&mut it)?)
            } else {
                None
            };
            fraction = grouping(&mut it)?;
            if precision.is_none() && fraction.is_none() {
                return Err(value_error("Format specifier missing precision"));
            }
            precision
        } else {
            None
        };
        let code = it.next().unwrap_or('\0');
        if it.next().is_some() || matches!(code, ',' | '_') {
            return Err(value_error(format!(
                "Invalid format specifier '{spec}' for object of type '{kind}'"
            )));
        }
        if let Some(sep) = group.or(fraction)
            && !"\0deEfFgG%".contains(code)
            && !(sep == '_' && "boxX".contains(code))
        {
            return Err(value_error(format!(
                "Cannot specify '{sep}' with '{code}'."
            )));
        }
        Ok(Self {
            fill,
            align,
            sign,
            normalize,
            alt,
            width,
            group,
            precision,
            fraction,
            code,
        })
    }
    fn sign(self, negative: bool) -> &'static str {
        if negative {
            "-"
        } else {
            match self.sign {
                Some('+') => "+",
                Some(' ') => " ",
                _ => "",
            }
        }
    }
    fn pad(self, prefix: &str, body: &str, numeric: bool) -> String {
        let padding = self.width.saturating_sub(prefix.len() + pytext::len(body));
        let pad = |n| std::iter::repeat_n(self.fill, n).collect::<String>();
        match self.align.unwrap_or(if numeric { '>' } else { '<' }) {
            '<' => format!("{prefix}{body}{}", pad(padding)),
            '>' => format!("{}{prefix}{body}", pad(padding)),
            '=' => format!("{prefix}{}{body}", pad(padding)),
            _ => format!(
                "{}{prefix}{body}{}",
                pad(padding / 2),
                pad(padding - padding / 2)
            ),
        }
    }
    fn grouped(self, prefix: &str, body: &str, radix: u32) -> String {
        if self.code == 'n' {
            let width = if self.align == Some('=') && self.fill == '0' {
                self.width.saturating_sub(prefix.len())
            } else {
                0
            };
            return stdlib::locale::number(body, width);
        }
        if self.group.is_none() && self.fraction.is_none() {
            return body.to_owned();
        }
        let each = if radix == 10 { 3 } else { 4 };
        let dot = if radix == 10 {
            body.find(['.', 'e', 'E', '%']).unwrap_or(body.len())
        } else {
            body.len()
        };
        let (digits, tail) = body.split_at(dot);
        if !digits.as_bytes().first().is_some_and(u8::is_ascii_hexdigit) {
            return body.to_owned();
        }
        let mut suffix = tail.to_owned();
        if let Some(sep) = self.fraction
            && let Some(fraction) = tail.strip_prefix('.')
        {
            suffix.clear();
            suffix.push('.');
            let end = fraction.find(['e', 'E', '%']).unwrap_or(fraction.len());
            for (idx, c) in fraction[..end].chars().enumerate() {
                if idx > 0 && idx % 3 == 0 {
                    suffix.push(sep)
                }
                suffix.push(c);
            }
            suffix.push_str(&fraction[end..]);
        }
        let Some(sep) = self.group else {
            return format!("{digits}{suffix}");
        };
        let mut len = digits.len();
        if self.align == Some('=') && self.fill == '0' {
            let width = self.width.saturating_sub(prefix.len() + suffix.len());
            // Zero fill is included in digit grouping, even if that requires
            // the result to grow one place beyond the specified width.
            len = len.max(width - width / (each + 1));
            if len + len.saturating_sub(1) / each < width {
                len += 1
            }
        }
        let mut result = String::new();
        for (idx, ch) in std::iter::repeat_n('0', len - digits.len())
            .chain(digits.chars())
            .enumerate()
        {
            if idx > 0 && (len - idx).is_multiple_of(each) {
                result.push(sep)
            }
            result.push(ch);
        }
        result.push_str(&suffix);
        result
    }
    fn integer(self, cx: &Vm, n: &BigInt) -> Py<String> {
        if self.precision.is_some() || self.fraction.is_some() {
            return Err(value_error(
                "Precision not allowed in integer format specifier",
            ));
        }
        if self.normalize {
            return Err(value_error(
                "Negative zero coercion (z) not allowed in integer format specifier",
            ));
        }
        if self.code == 'c' {
            if self.alt || self.sign.is_some() || self.group.is_some() {
                return Err(value_error(
                    "invalid format specifier for integer character",
                ));
            }
            let c = n
                .to_u32()
                .and_then(char::from_u32)
                .ok_or_else(|| overflow("invalid code point"))?;
            return Ok(self.pad("", &c.to_string(), true));
        }
        let radix = match self.code {
            'b' => 2,
            'o' => 8,
            'x' | 'X' => 16,
            'd' | 'n' | '\0' => 10,
            c => {
                return Err(value_error(format!(
                    "Unknown format code '{c}' for object of type 'int'"
                )));
            }
        };
        if radix != 10 && self.group == Some(',') {
            return Err(value_error(
                "Cannot specify ',' with non-decimal presentation",
            ));
        }
        let mut prefix = self.sign(n.is_negative()).to_owned();
        if self.alt && radix != 10 {
            prefix.push('0');
            prefix.push(self.code)
        }
        let mut digits = if radix == 10 {
            cx.integer_string(&n.abs())?
        } else {
            n.abs().to_str_radix(radix)
        };
        if self.code == 'X' {
            digits.make_ascii_uppercase()
        }
        Ok(self.pad(&prefix, &self.grouped(&prefix, &digits, radix), true))
    }
    fn float(self, n: f64, complex: bool) -> Py<String> {
        let p = self.precision.unwrap_or(6);
        let code = self.code;
        let x = n.abs();
        let mut body = match code {
            'f' | 'F' => fixed(x, p, self.alt),
            '%' => format!("{}%", fixed(x * 100.0, p, self.alt)),
            'e' | 'E' => scientific(x, p, self.alt),
            'g' | 'G' | 'n' | '\0' if self.precision.is_some() || code != '\0' => {
                general(x, p, self.alt, code == '\0' && !complex)
            }
            '\0' => {
                let mut s = if complex {
                    plain_float(x)
                } else {
                    float_text(x)
                };
                if self.alt && x.is_finite() && !s.contains('.') {
                    s.insert(s.find('e').unwrap_or(s.len()), '.');
                }
                s
            }
            _ => {
                return Err(value_error(format!(
                    "Unknown format code '{code}' for object of type 'float'"
                )));
            }
        };
        if code.is_uppercase() {
            body.make_ascii_uppercase()
        } else {
            body.make_ascii_lowercase()
        }
        let zero = self.normalize
            && body
                .split(['e', 'E', '%'])
                .next()
                .unwrap()
                .bytes()
                .all(|c| matches!(c, b'0' | b'.'));
        let prefix = self.sign(n.is_sign_negative() && !n.is_nan() && !zero);
        Ok(self.pad(prefix, &self.grouped(prefix, &body, 10), true))
    }
    fn complex(self, re: f64, im: f64) -> Py<String> {
        if self.fill == '0' || self.align == Some('=') || self.code == '%' {
            return Err(value_error("Invalid format specifier for complex"));
        }
        let default = self.code == '\0';
        let part = Self { width: 0, ..self };
        let result = if default && re == 0.0 && !re.is_sign_negative() {
            format!("{}j", part.float(im, true)?)
        } else {
            let both = format!(
                "{}{}j",
                part.float(re, true)?,
                Self {
                    sign: Some('+'),
                    ..part
                }
                .float(im, true)?
            );
            if default { format!("({both})") } else { both }
        };
        Ok(self.pad("", &result, true))
    }
}
fn fixed(x: f64, p: usize, alt: bool) -> String {
    if !x.is_finite() {
        return float_text(x);
    }
    // No finite binary64 value needs over 1074 decimal fractional digits.
    let used = p.min(1074);
    let mut result = format!("{x:.used$}");
    if alt && used == 0 {
        result.push('.')
    }
    result.extend(std::iter::repeat_n('0', p - used));
    result
}
fn scientific(x: f64, p: usize, alt: bool) -> String {
    if !x.is_finite() {
        return float_text(x);
    }
    let used = p.min(1074);
    let text = format!("{x:.used$e}");
    let (m, e) = text.split_once('e').unwrap();
    let exponent = e.parse::<i32>().unwrap();
    let dot = if alt && used == 0 { "." } else { "" };
    format!("{m}{dot}{}e{exponent:+03}", "0".repeat(p - used))
}
pub(crate) fn general(x: f64, precision: usize, alt: bool, decimal: bool) -> String {
    if !x.is_finite() {
        return float_text(x);
    }
    let p = precision.max(1);
    let sci = scientific(x, p - 1, alt);
    // The rounded exponent determines the presentation (e.g. 999.9 at .3g).
    let exp = sci.split_once('e').unwrap().1.parse::<i32>().unwrap();
    let s = if exp < -4 || exp >= p as i32 - i32::from(decimal) {
        sci
    } else {
        fixed(x, (p as i32 - exp - 1) as usize, alt)
    };
    if alt {
        return s;
    }
    let (m, suffix) = s.split_at(s.find('e').unwrap_or(s.len()));
    let digits = if m.contains('.') {
        m.trim_end_matches('0').trim_end_matches('.')
    } else {
        m
    };
    if decimal && suffix.is_empty() && !digits.contains('.') {
        format!("{digits}.0")
    } else {
        format!("{digits}{suffix}")
    }
}
impl Vm {
    pub fn format(&mut self, x: &V, conversion: u8, spec: &str) -> Py<String> {
        if conversion != 0 {
            let s = match conversion {
                b'r' => self.repr(x)?,
                b'a' => self.ascii(x)?,
                b's' => self.string(x)?,
                _ => return Err(value_error("Unknown conversion specifier")),
            };
            if spec.is_empty() {
                return Ok(s);
            }
            return self.format(&V::str(s), 0, spec);
        }
        if (x.is_user() || x.class_name().is_some())
            && let Some(m) = self.special(x, "__format__")?
        {
            return Ok(self.call1(&m, &V::str(spec))?.as_str()?.into());
        }
        if spec.is_empty() {
            return self.string(x);
        }
        let x = x.storage();
        if x.text().is_none() && !x.is_num() && !matches!(x.obj(), Some(Obj::Complex(..))) {
            return Err(ty(format!(
                "unsupported format string passed to {}.__format__",
                x.type_name()
            )));
        }
        let f = Spec::parse(spec, &x.type_name())?;
        if let Some(s) = x.text() {
            if f.normalize {
                return Err(value_error(
                    "Negative zero coercion (z) not allowed in string format specifier",
                ));
            }
            if let Some(sign) = f.sign {
                return Err(value_error(if sign == ' ' {
                    "Space not allowed in string format specifier"
                } else {
                    "Sign not allowed in string format specifier"
                }));
            }
            if !matches!(f.code, 's' | '\0')
                || f.alt
                || f.normalize
                || f.group.is_some()
                || f.fraction.is_some()
                || f.align == Some('=')
            {
                return Err(value_error("Invalid format specifier for str"));
            }
            let text = pytext::units(s)
                .take(f.precision.unwrap_or(usize::MAX))
                .collect::<String>();
            Ok(f.pad("", &text, false))
        } else if x.is_int() && !matches!(f.code, 'f' | 'F' | 'e' | 'E' | 'g' | 'G' | '%') {
            f.integer(self, &x.integer().unwrap())
        } else if let Some(Obj::Complex(a, b)) = x.obj() {
            f.complex(*a, *b)
        } else {
            f.float(x.as_f64()?, false)
        }
    }
}
