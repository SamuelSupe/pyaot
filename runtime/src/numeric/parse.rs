use super::*;

fn decimal_input(s: &str) -> Option<String> {
    let input = pyaot_unicode::decimal_ascii(s);
    let bytes = input.as_bytes();
    for (i, c) in bytes.iter().enumerate() {
        if *c == b'_'
            && (i == 0
                || !bytes[i - 1].is_ascii_digit()
                || !bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            return None;
        }
    }
    Some(input.replace('_', ""))
}
pub(crate) fn parse_complex(text: &str) -> Py {
    let bad = || value_error("complex() arg is a malformed string");
    let s = text.trim();
    let s = if let Some(open) = s.strip_prefix('(') {
        open.strip_suffix(')').ok_or_else(bad)?.trim()
    } else {
        s
    };
    let s = decimal_input(s).ok_or_else(bad)?;
    let Some(v) = s.strip_suffix(['j', 'J']) else {
        return s.parse().map(|x| V::complex(x, 0.0)).map_err(|_| bad());
    };
    let point = v
        .char_indices()
        .skip(1)
        .find(|(i, c)| matches!(c, '-' | '+') && !v[..*i].ends_with(['e', 'E']))
        .map(|(i, _)| i);
    let (real, imag) = if let Some(i) = point {
        (v[..i].parse::<f64>().map_err(|_| bad())?, &v[i..])
    } else {
        (0.0, v)
    };
    let imag = match imag {
        "" | "+" => 1.0,
        "-" => -1.0,
        _ => imag.parse::<f64>().map_err(|_| bad())?,
    };
    Ok(V::complex(real, imag))
}

impl Vm {
    pub fn index_integer(&mut self, obj: &V) -> Py<BigInt> {
        if let Some(n) = obj.storage().integer() {
            return Ok(n);
        }
        if let Some(f) = self.special(obj, "__index__")? {
            let out = self.call0(&f)?;
            if (out.is_user() || out.type_name() == "bool") && out.storage().integer().is_some() {
                self.warn("DeprecationWarning",&format!("__index__ returned non-int (type {}). Returning a strict subclass of int is deprecated.",out.type_name()),1)?;
            }
            return out.storage().integer().ok_or_else(|| {
                ty(format!(
                    "__index__ returned non-int (type {})",
                    out.type_name()
                ))
            });
        }
        Err(ty(format!(
            "'{}' object cannot be interpreted as an integer",
            obj.type_name()
        )))
    }
    pub fn real(&mut self, x: &V) -> Py<f64> {
        if x.is_user()
            && let Some(m) = self.special(x, "__float__")?
        {
            let v = self.call0(&m)?;
            if let Some(Obj::Float(f)) = v.storage().obj() {
                if v.is_user() {
                    self.warn("DeprecationWarning",&format!("__float__ returned non-float (type {}). Returning a strict subclass of float is deprecated.",v.type_name()),1)?;
                }
                return Ok(*f);
            }
            return Err(ty(format!(
                "{}.__float__ returned non-float (type {})",
                x.type_name(),
                v.type_name()
            )));
        }
        if x.storage().is_num() {
            return x.as_f64();
        }
        V::big(self.index_integer(x)?).as_f64()
    }
    pub fn parse_float(&mut self, x: &V) -> Py {
        if x.is_float() {
            return Ok(x.clone());
        }
        if x.is_user() && self.class_lookup(&self.type_of(x)?, "__float__").is_some() {
            return self.real(x).map(V::float);
        }
        let text = match x.storage().obj() {
            Some(Obj::Str(text)) => text.to_string(),
            _ if x.is_buffer() => {
                let bytes = methods::binary::bytes_data(x)?;
                if !bytes.is_ascii() {
                    return Err(value_error(format!(
                        "could not convert string to float: {}",
                        self.repr(x)?
                    )));
                }
                String::from_utf8(bytes).unwrap()
            }
            _ if x.storage().is_num() || self.special(x, "__index__")?.is_some() => {
                return self.real(x).map(V::float);
            }
            _ => {
                return Err(ty(format!(
                    "float() argument must be a string or a real number, not '{}'",
                    x.type_name()
                )));
            }
        };
        if let Some(v) = decimal_input(text.trim()).and_then(|s| s.parse::<f64>().ok()) {
            return Ok(V::float(v));
        }
        Err(value_error(format!(
            "could not convert string to float: {}",
            self.repr(x)?
        )))
    }
    pub fn make_complex(&mut self, args: &[V], kw: &Kw) -> Py {
        let [real, imag] = named("complex", args, kw, ["real", "imag"], 0)?;
        let single = args.len() == 1 && kw.is_empty();
        if single && let Some(text) = args[0].text() {
            return parse_complex(text);
        }
        if single && matches!(args[0].obj(), Some(Obj::Complex(..))) {
            return Ok(args[0].clone());
        }
        let mut part = |v: Option<&V>, name: &str| -> Py<(f64, Option<f64>)> {
            let Some(v) = v else { return Ok((0.0, None)) };
            let msg = if single {
                format!(
                    "complex() argument must be a string or a number, not {}",
                    v.type_name()
                )
            } else {
                format!(
                    "complex() argument '{name}' must be a real number, not {}",
                    v.type_name()
                )
            };
            let converted = if name == "real"
                && v.is_user()
                && let Some(f) = self.special(v, "__complex__")?
            {
                let result = self.call0(&f)?;
                if !matches!(result.storage().obj(), Some(Obj::Complex(..))) {
                    return Err(ty(format!(
                        "__complex__ returned non-complex (type {})",
                        result.type_name()
                    )));
                }
                if result.is_user() {
                    self.warn(
                        "DeprecationWarning",
                        "__complex__ returned a strict subclass of complex",
                        1,
                    )?;
                }
                result
            } else {
                v.clone()
            };
            if let Some(Obj::Complex(a, b)) = converted.storage().obj() {
                if !single {
                    self.warn("DeprecationWarning", &msg, 1)?;
                }
                return Ok((*a, Some(*b)));
            }
            if !v.storage().is_num()
                && !self.type_of(v).is_ok_and(|cls| {
                    ["__float__", "__index__"]
                        .iter()
                        .any(|n| self.class_lookup(&cls, n).is_some())
                })
            {
                return Err(ty(msg));
            }
            Ok((self.real(v)?, None))
        };
        let (a, b) = part(real, "real")?;
        let (c, d) = part(imag, "imag")?;
        let re = if let Some(d) = d { a - d } else { a };
        let im = if let Some(b) = b {
            if imag.is_none() { b } else { b + c }
        } else {
            c
        };
        Ok(V::complex(re, im))
    }
    // Round once at the final binary exponent, including gradual underflow.
    // Truncating the input to a fixed number of hex digits double rounds
    // ties and loses information in a long non-zero suffix.
    pub fn float_from_hex(&mut self, input: &str) -> Py {
        let bad = || value_error("invalid hexadecimal floating-point string");
        if !input.is_ascii() {
            return Err(bad());
        }
        let text = input.trim().to_ascii_lowercase();
        let sign = if text.starts_with('-') { -1.0 } else { 1.0 };
        let raw = text.strip_prefix(['-', '+']).unwrap_or(&text);
        if matches!(raw, "inf" | "infinity" | "nan") {
            return Ok(V::float(
                sign * if raw == "nan" {
                    f64::NAN
                } else {
                    f64::INFINITY
                },
            ));
        }
        let body = raw.strip_prefix("0x").unwrap_or(raw);
        let (mantissa, e) = body.split_once('p').unwrap_or((body, "0"));
        let unsigned = e.strip_prefix(['-', '+']).unwrap_or(e);
        if unsigned.is_empty() || !unsigned.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        let mut exponent = 0i64;
        for d in unsigned.bytes() {
            exponent = exponent
                .saturating_mul(10)
                .saturating_add(i64::from(d - b'0'))
        }
        if e.starts_with('-') {
            exponent = -exponent
        }
        let (whole, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = format!("{whole}{frac}");
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad());
        }
        let n = num_bigint::BigUint::parse_bytes(digits.as_bytes(), 16).ok_or_else(bad)?;
        if n.is_zero() {
            return Ok(V::float(sign * 0.0));
        }
        let offset = exponent.saturating_sub(4 * frac.len() as i64);
        let bits = n.bits() as i64;
        let top = offset.saturating_add(bits - 1);
        if top > 1023 {
            return Err(overflow(
                "hexadecimal value too large to represent as a float",
            ));
        }
        if top < -1075 {
            return Ok(V::float(sign * 0.0));
        }
        let shift = (bits - 53).max(-1074 - offset).max(0) as u64;
        let mut units = (&n >> shift).to_u64().unwrap();
        if shift > 0
            && n.bit(shift - 1)
            && (units % 2 == 1 || n.trailing_zeros().unwrap() < shift - 1)
        {
            units += 1
        }
        let power = offset + shift as i64;
        self.math_call(
            "ldexp",
            &[V::float(sign * units as f64), V::int(power)],
            &Kw::new(),
        )
    }
    pub fn check_digits(&self, digits: usize) -> Py<()> {
        let max = self.max_digits;
        if max != 0 && digits > max {
            return Err(value_error(format!(
                "Exceeds the limit ({max} digits) for integer string conversion: value has {digits} digits; use sys.set_int_max_str_digits() to increase the limit"
            )));
        }
        Ok(())
    }
    pub fn integer_string(&self, n: &BigInt) -> Py<String> {
        if self.max_digits > 0 && n.bits() > (self.max_digits as u64 * 3322 / 1000 + 1) {
            return Err(value_error(format!(
                "Exceeds the limit ({} digits) for integer string conversion; use sys.set_int_max_str_digits() to increase the limit",
                self.max_digits
            )));
        }
        let text = n.to_string();
        self.check_digits(text.trim_start_matches('-').len())?;
        Ok(text)
    }
    pub fn parse_int(&self, text: &str, base: i64) -> Py {
        if base != 0 && !(2..=36).contains(&base) {
            return Err(value_error("int() base must be >= 2 and <= 36, or 0"));
        }
        let bad = || {
            value_error(format!(
                "invalid literal for int() with base {base}: {}",
                convert::quote(text, false, false)
            ))
        };
        let t = pyaot_unicode::decimal_ascii(text.trim());
        let negative = t.starts_with('-');
        let mut digits = t.strip_prefix(['+', '-']).unwrap_or(&t);
        let mut radix = base as u32;
        let mut prefix = false;
        for (p, b) in [("0x", 16), ("0o", 8), ("0b", 2)] {
            if (radix == 0 || radix == b)
                && digits.get(..2).is_some_and(|s| s.eq_ignore_ascii_case(p))
            {
                radix = b;
                digits = &digits[2..];
                prefix = true;
                break;
            }
        }
        if radix == 0 {
            radix = 10;
            if digits.starts_with('0') && digits.chars().any(|c| !matches!(c, '0' | '_')) {
                return Err(bad());
            }
        }
        if digits.ends_with('_') || digits.contains("__") || digits.starts_with('_') && !prefix {
            return Err(bad());
        }
        let digits = digits.replace('_', "");
        if digits.starts_with(['-', '+']) || !digits.is_ascii() {
            return Err(bad());
        }
        if !radix.is_power_of_two() {
            self.check_digits(digits.len())?;
        }
        let n = BigInt::parse_bytes(digits.as_bytes(), radix).ok_or_else(bad)?;
        Ok(V::big(if negative { -n } else { n }))
    }
}
