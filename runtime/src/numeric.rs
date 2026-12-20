use super::*;
mod operations;
mod parse;
use num_integer::Integer;

fn zero_div(msg: &str) -> V {
    err("ZeroDivisionError", msg)
}
fn bad_op(op: &str, a: &V, b: &V) -> V {
    ty(format!(
        "unsupported operand type(s) for {op}: '{}' and '{}'",
        a.type_name(),
        b.type_name()
    ))
}
fn slot(op: &str) -> &'static str {
    match op {
        "+" => "add",
        "-" => "sub",
        "*" => "mul",
        "/" => "truediv",
        "//" => "floordiv",
        "%" => "mod",
        "**" => "pow",
        "@" => "matmul",
        "<<" => "lshift",
        ">>" => "rshift",
        "&" => "and",
        "|" => "or",
        "^" => "xor",
        _ => "unknown",
    }
}
pub fn float_divmod(x: f64, y: f64) -> (f64, f64) {
    let mut rem = x % y;
    let mut d = (x - rem) / y;
    if rem != 0.0 {
        if (rem < 0.0) != (y < 0.0) {
            rem += y;
            d -= 1.0;
        }
    } else {
        rem = 0.0f64.copysign(y)
    }
    let quotient = if d == 0.0 {
        0.0f64.copysign(x / y)
    } else {
        let mut q = d.floor();
        if d - q > 0.5 {
            q += 1.0
        }
        q
    };
    (quotient, rem)
}
pub fn pair(x: &V) -> Py<(f64, f64)> {
    if let Some(Obj::Complex(a, b)) = x.obj() {
        Ok((*a, *b))
    } else {
        Ok((x.as_f64()?, 0.0))
    }
}
// Infinity recovery follows the arithmetic rules used for C99 complex
// values and CPython 3.15 Objects/complexobject.c. Preserve signed zeros.
fn inf_unit(x: f64) -> f64 {
    (if x.is_infinite() { 1.0f64 } else { 0.0 }).copysign(x)
}
fn clear_nan(x: f64) -> f64 {
    if x.is_nan() { 0.0f64.copysign(x) } else { x }
}
fn multiply((mut a, mut b): (f64, f64), (mut c, mut d): (f64, f64)) -> (f64, f64) {
    let products = (a * c, b * d, a * d, b * c);
    let result = (products.0 - products.1, products.2 + products.3);
    if !result.0.is_nan() || !result.1.is_nan() {
        return result;
    }
    let mut recover = false;
    if a.is_infinite() || b.is_infinite() {
        a = inf_unit(a);
        b = inf_unit(b);
        c = clear_nan(c);
        d = clear_nan(d);
        recover = true;
    }
    if c.is_infinite() || d.is_infinite() {
        c = inf_unit(c);
        d = inf_unit(d);
        a = clear_nan(a);
        b = clear_nan(b);
        recover = true;
    }
    if !recover
        && [products.0, products.1, products.2, products.3]
            .into_iter()
            .any(f64::is_infinite)
    {
        a = clear_nan(a);
        b = clear_nan(b);
        c = clear_nan(c);
        d = clear_nan(d);
        recover = true;
    }
    if recover {
        (
            f64::INFINITY * (a * c - b * d),
            f64::INFINITY * (a * d + b * c),
        )
    } else {
        result
    }
}
// Avoid adding a synthetic imaginary zero. It can change the sign of a result
// or produce an extra NaN when the denominator is infinite.
fn real_over_complex(x: f64, p: f64, q: f64) -> Py<(f64, f64)> {
    if p == 0.0 && q == 0.0 {
        return Err(zero_div("complex division by zero"));
    }
    let (a, b) = if p.abs() >= q.abs() {
        let r = q / p;
        let d = p + q * r;
        (x / d, -x * r / d)
    } else if q.abs() >= p.abs() {
        let r = p / q;
        let d = p * r + q;
        (x * r / d, -x / d)
    } else {
        (f64::NAN, f64::NAN)
    };
    if a.is_nan() && b.is_nan() && x.is_finite() && (p.is_infinite() || q.is_infinite()) {
        return Ok((0.0 * (x * inf_unit(p)), 0.0 * (-x * inf_unit(q))));
    }
    Ok((a, b))
}
pub(crate) fn quotient((x, y): (f64, f64), (p, q): (f64, f64)) -> Py<(f64, f64)> {
    if p == 0.0 && q == 0.0 {
        return Err(zero_div("complex division by zero"));
    }
    let value = if p.abs() >= q.abs() {
        let z = q / p;
        let d = p + q * z;
        ((x + y * z) / d, (y - x * z) / d)
    } else {
        let z = p / q;
        let d = p * z + q;
        ((x * z + y) / d, (y * z - x) / d)
    };
    if value.0.is_nan() && value.1.is_nan() {
        if (x.is_infinite() || y.is_infinite()) && p.is_finite() && q.is_finite() {
            let (a, b) = (inf_unit(x), inf_unit(y));
            return Ok((
                f64::INFINITY * (a * p + b * q),
                f64::INFINITY * (b * p - a * q),
            ));
        }
        if (p.is_infinite() || q.is_infinite()) && x.is_finite() && y.is_finite() {
            let (a, b) = (inf_unit(p), inf_unit(q));
            return Ok((0.0 * (x * a + y * b), 0.0 * (y * a - x * b)));
        }
    }
    Ok(value)
}
fn complex_pow(base: (f64, f64), power: (f64, f64)) -> Py<(f64, f64)> {
    let (x, y) = base;
    let (p, q) = power;
    let result = if q == 0.0 && p.abs() <= 100.0 && p.fract() == 0.0 {
        let mut value = (1.0, 0.0);
        let mut n = p.abs() as u32;
        let mut factor = base;
        while n != 0 {
            if n & 1 != 0 {
                value = multiply(value, factor)
            }
            n >>= 1;
            if n != 0 {
                factor = multiply(factor, factor)
            }
        }
        if p < 0.0 {
            if value == (0.0, 0.0) {
                return Err(zero_div("0.0 to a negative or complex power"));
            }
            quotient((1.0, 0.0), value)?
        } else {
            value
        }
    } else if x == 0.0 && y == 0.0 {
        if q != 0.0 || p < 0.0 {
            return Err(zero_div("0.0 to a negative or complex power"));
        }
        (0.0, 0.0)
    } else {
        let mag = x.hypot(y);
        let theta = y.atan2(x);
        let mut r = mag.powf(p);
        let mut angle = p * theta;
        if q != 0.0 {
            r /= (q * theta).exp();
            angle += q * mag.ln();
        }
        (r * angle.cos(), r * angle.sin())
    };
    if result.0.is_infinite() || result.1.is_infinite() {
        return Err(overflow("complex exponentiation"));
    }
    Ok(result)
}
fn complex_op(op: &str, a: &V, b: &V) -> Py {
    let (x, y) = pair(a)?;
    let (p, q) = pair(b)?;
    let (real, imag) = match op {
        "+" if b.is_num() => (x + p, y),
        "+" if a.is_num() => (x + p, q),
        "-" if b.is_num() => (x - p, y),
        "-" if a.is_num() => (x - p, -q),
        "*" if b.is_num() => (x * p, y * p),
        "*" if a.is_num() => (x * p, x * q),
        "/" if b.is_num() && p != 0.0 => (x / p, y / p),
        "+" => (x + p, y + q),
        "-" => (x - p, y - q),
        "*" => multiply((x, y), (p, q)),
        "/" if a.is_num() => real_over_complex(x, p, q)?,
        "/" => quotient((x, y), (p, q))?,
        "**" => complex_pow((x, y), (p, q))?,
        _ => return Err(bad_op(op, a, b)),
    };
    Ok(V::complex(real, imag))
}
fn float_op(op: &str, a: &V, b: &V) -> Py {
    let x = a.as_f64()?;
    let y = b.as_f64()?;
    Ok(V::float(match op {
        "+" => x + y,
        "-" => x - y,
        "*" => x * y,
        "/" if y == 0.0 => return Err(zero_div("float division by zero")),
        "/" => x / y,
        "//" if y == 0.0 => return Err(zero_div("float floor division by zero")),
        "//" => float_divmod(x, y).0,
        "%" if y == 0.0 => return Err(zero_div("float modulo")),
        "%" => float_divmod(x, y).1,
        "**" if x == 0.0 && y < 0.0 && y.is_finite() => {
            return Err(zero_div("0.0 cannot be raised to a negative power"));
        }
        "**" if x.is_finite() && x < 0.0 && y.is_finite() && y.fract() != 0.0 => {
            return complex_op(op, a, b);
        }
        "**" => {
            let p = x.powf(y);
            if p.is_infinite() && x.is_finite() && y.is_finite() {
                return Err(overflow("numerical result out of range"));
            }
            p
        }
        _ => return Err(bad_op(op, a, b)),
    }))
}
// Divide with enough guard bits for conversion even when both operands exceed
// the float range. Round ties to even before scaling the exact quotient.
fn true_div(x: &BigInt, y: &BigInt) -> Py {
    if y.is_zero() {
        return Err(zero_div("division by zero"));
    }
    let negative = x.is_negative() != y.is_negative();
    if x.is_zero() {
        return Ok(V::float(if negative { -0.0 } else { 0.0 }));
    }
    let mut e = x.bits() as i64 - y.bits() as i64;
    if e > 1024 {
        return Err(overflow("integer division result too large for a float"));
    }
    if e < -1075 {
        return Ok(V::float(if negative { -0.0 } else { 0.0 }));
    }
    let x = x.magnitude();
    let y = y.magnitude();
    if (e >= 0 && *x < (y << e as usize)) || (e < 0 && (x << (-e) as usize) < *y) {
        e -= 1;
    }
    let scale = (52 - e).min(1074);
    let (dividend, divisor) = if scale >= 0 {
        (x << scale as usize, y.clone())
    } else {
        (x.clone(), y << (-scale) as usize)
    };
    let (q, r) = dividend.div_rem(&divisor);
    let mut q = q.to_u64().unwrap();
    let twice = r << 1usize;
    if twice > divisor || (twice == divisor && (q & 1) != 0) {
        q += 1;
    }
    let mut result = if scale > 1022 {
        (q as f64 * 2f64.powi(-1022)) * 2f64.powi((1022 - scale) as i32)
    } else {
        q as f64 * 2f64.powi(-scale as i32)
    };
    if !result.is_finite() {
        return Err(overflow("integer division result too large for a float"));
    }
    if negative {
        result = -result;
    }
    Ok(V::float(result))
}
fn int_op(op: &str, a: &V, b: &V) -> Py {
    if let (Some(x), Some(y)) = (a.small(), b.small()) {
        let small = match op {
            "+" => x.checked_add(y),
            "-" => x.checked_sub(y),
            "*" => x.checked_mul(y),
            "|" => Some(x | y),
            "&" => Some(x & y),
            "^" => Some(x ^ y),
            "//" | "%" if y != 0 => {
                let (q, r) = (x / y, x % y);
                let adjust = r != 0 && (x < 0) != (y < 0);
                Some(if op == "//" {
                    q - i64::from(adjust)
                } else if adjust {
                    r + y
                } else {
                    r
                })
            }
            _ => None,
        };
        if let Some(v) = small {
            if matches!(op, "&" | "|" | "^") && a.type_name() == "bool" && b.type_name() == "bool" {
                return Ok(V::bool(v != 0));
            }
            return Ok(V::int(v));
        }
    }
    let x = a.integer().unwrap();
    let y = b.integer().unwrap();
    Ok(V::big(match op {
        "+" => x + y,
        "-" => x - y,
        "*" => x * y,
        "|" => x | y,
        "&" => x & y,
        "^" => x ^ y,
        "/" => return true_div(&x, &y),
        "//" | "%" if y.is_zero() => {
            return Err(zero_div(if op == "%" {
                "integer modulo by zero"
            } else {
                "integer division or modulo by zero"
            }));
        }
        "//" => x.div_floor(&y),
        "%" => x.mod_floor(&y),
        "<<" | ">>" if y.is_negative() => return Err(value_error("negative shift count")),
        ">>" => {
            &x >> y
                .to_usize()
                .unwrap_or(usize::MAX)
                .min(x.bits() as usize + 1)
        }
        "<<" if x.is_zero() => x,
        "<<" => {
            let s = y
                .to_usize()
                .filter(|x| *x <= 536_870_912)
                .ok_or_else(|| overflow("too many digits in integer"))?;
            x << s
        }
        "**" if y.is_negative() => return float_op(op, a, b),
        "**" if y.is_zero() => BigInt::one(),
        "**" if x.is_zero() || x.is_one() => x,
        "**" if x == BigInt::from(-1) => {
            if y.is_odd() {
                x
            } else {
                BigInt::one()
            }
        }
        "**" => {
            let n = y
                .to_u32()
                .filter(|&n| x.bits().saturating_mul(n as u64) <= 536_870_912)
                .ok_or_else(|| overflow("too many digits in integer"))?;
            x.pow(n)
        }
        _ => return Err(bad_op(op, a, b)),
    }))
}
impl Vm {
    pub fn unary(&mut self, op: &str, a: &V) -> Py {
        if let Some(target) = a.proxy_value()? {
            return self.unary(op, &target);
        }
        if op == "not" {
            return Ok(V::bool(!self.truth(a)?));
        }
        if let Some(x) = a.integer() {
            return Ok(V::big(match op {
                "+" => x,
                "-" => -x,
                "~" => !x,
                _ => return Err(ty("invalid integer operation")),
            }));
        }
        if op != "~" {
            if let Some(Obj::Float(f)) = a.obj() {
                return Ok(V::float(if op == "-" { -*f } else { *f }));
            }
            if let Some(Obj::Complex(x, y)) = a.obj() {
                return Ok(if op == "-" {
                    V::complex(-*x, -*y)
                } else {
                    a.clone()
                });
            }
        }
        let name = match op {
            "-" => "__neg__",
            "+" => "__pos__",
            _ => "__invert__",
        };
        if let Some(m) = self.special(a, name)? {
            return self.call0(&m);
        }
        if let Some(data) = a.payload() {
            return self.unary(op, data);
        }
        Err(ty(format!(
            "bad operand type for unary {op}: '{}'",
            a.type_name()
        )))
    }
    pub fn inplace(&mut self, op: &str, a: &V, b: &V) -> Py {
        if let Some(target) = a.proxy_value()? {
            return self.inplace(op, &target, b);
        }
        if op == "|"
            && let Some(Obj::FrameLocals(env)) = a.obj()
        {
            let out = self.proxy_methods(a, env, "__ior__", std::slice::from_ref(b), &Kw::new())?;
            if !out.identical(&V::NOT_IMPL) {
                return Ok(out);
            }
            return self.binary(op, a, b);
        }
        if matches!(op, "+" | "*")
            && matches!(a.obj(), Some(Obj::List(_) | Obj::ByteArray(_)))
            && b.is_user()
            && let Some(m) = self.special(b, if op == "+" { "__radd__" } else { "__rmul__" })?
        {
            let value = self.call1(&m, a)?;
            if !value.identical(&V::NOT_IMPL) {
                return Ok(value);
            }
        }
        if op == "|" && matches!(a.obj(), Some(Obj::Proxy(_))) {
            return Err(ty("'|=' is not supported by mappingproxy"));
        }
        if a.is_user()
            && let Some(m) = self.special(a, &format!("__i{}__", slot(op)))?
        {
            let r = self.call1(&m, b)?;
            if !r.identical(&V::NOT_IMPL) {
                return Ok(r);
            }
        }
        if let Some(data) = a.payload()
            && matches!(
                (data.type_name().as_ref(), op),
                ("list" | "bytearray", "+" | "*") | ("dict", "|") | ("set", "|" | "&" | "-" | "^")
            )
        {
            let result = self.inplace(op, data, b.storage())?;
            return Ok(if result.identical(data) {
                a.clone()
            } else {
                result
            });
        }
        match (op, a.obj()) {
            ("+", Some(Obj::ByteArray(data))) => {
                let tail = methods::binary::bytes_data(b)?;
                data.check_resize(!tail.is_empty())?;
                data.borrow_mut().extend(tail);
                return Ok(a.clone());
            }
            ("*", Some(Obj::ByteArray(data))) => {
                let count = self.index(b)?;
                data.check_resize(count != 1 && !data.borrow().is_empty())?;
                let x = self.repeat(a, count)?;
                let Some(Obj::ByteArray(other)) = x.obj() else {
                    unreachable!()
                };
                data.replace(other.take());
                return Ok(a.clone());
            }
            ("+", Some(Obj::List(_))) => {
                self.extend(a, b)?;
                return Ok(a.clone());
            }
            ("*", Some(Obj::List(l))) => {
                let count = self.index(b)?;
                let x = self.repeat(a, count)?;
                *l.borrow_mut() = x.as_list()?.take();
                return Ok(a.clone());
            }
            ("|", Some(Obj::Dict(_, false))) => {
                self.update(a, b, false)?;
                return Ok(a.clone());
            }
            ("|" | "&" | "-" | "^", Some(Obj::Set(m, false))) if b.is_set() => {
                let x = self.set_op(op, a, b)?;
                m.replace_from(x.map()?);
                return Ok(a.clone());
            }
            _ => {}
        }
        self.binary_operation(op, a, b, true)
    }
    pub fn binary(&mut self, op: &str, a: &V, b: &V) -> Py {
        self.binary_operation(op, a, b, false)
    }
    fn binary_operation(&mut self, op: &str, a: &V, b: &V, in_place: bool) -> Py {
        if let Some(target) = b.proxy_value()? {
            return self.binary(op, a, &target);
        }
        if op == "|"
            && matches!(a.obj(), Some(Obj::Dict(_, true)))
            && b.is_user()
            && matches!(b.storage().obj(), Some(Obj::Dict(_, false)))
        {
            // A mutable mapping subclass is not a subclass of frozendict.
            // The left immutable mapping gets the first opportunity to merge.
            let result = V::new(Obj::Dict(Box::default(), true));
            self.update(&result, a, false)?;
            self.update(&result, b, false)?;
            return Ok(result);
        }
        if let Some(target) = a.proxy_value()? {
            return self.binary(op, &target, b);
        }
        if op == "|"
            && let Some(Obj::FrameLocals(env)) = a.obj()
        {
            return self.binary(op, &self.locals_snapshot(env.as_env())?, b);
        }
        if op == "|"
            && let Some(Obj::FrameLocals(env)) = b.obj()
        {
            return self.binary(op, a, &self.locals_snapshot(env.as_env())?);
        }
        if op == "|" {
            if let Some(Obj::Proxy(d)) = a.obj() {
                return self.binary(op, d, b);
            }
            if let Some(Obj::Proxy(d)) = b.obj() {
                return self.binary(op, a, d);
            }
        }
        if a.is_int() && b.is_int() {
            return int_op(op, a, b);
        }
        if a.is_num() && b.is_num() {
            return float_op(op, a, b);
        }
        if (matches!(a.obj(), Some(Obj::Complex(..))) || matches!(b.obj(), Some(Obj::Complex(..))))
            && (a.is_num() || matches!(a.obj(), Some(Obj::Complex(..))))
            && (b.is_num() || matches!(b.obj(), Some(Obj::Complex(..))))
        {
            return complex_op(op, a, b);
        }
        if a.is_user() || b.is_user() || a.class_name().is_some() || b.class_name().is_some() {
            let name = slot(op);
            if let Some(v) =
                self.dispatch_pair(a, b, &format!("__{name}__"), &format!("__r{name}__"), false)?
            {
                return Ok(v);
            }
            if a.payload().is_some() || b.payload().is_some() {
                // A user override that declined the operation has replaced
                // the base slot. Only an inherited slot may try the payload.
                let left = self.type_of(a)?;
                let right = self.type_of(b)?;
                let forward = self.class_lookup(&left, &format!("__{name}__")).is_some();
                let reverse = self.class_lookup(&right, &format!("__r{name}__")).is_some();
                if forward && (left.identical(&right) || reverse) {
                    return Err(ty(format!(
                        "unsupported operand type(s) for {op}: '{}' and '{}'",
                        a.type_name(),
                        b.type_name()
                    )));
                }
                return self.binary(op, a.storage(), b.storage());
            }
        }
        match (op, a.obj(), b.obj()) {
            (
                "+",
                Some(Obj::Record { kind: a_kind, .. }),
                Some(Obj::Record { kind: b_kind, .. }),
            ) if a_kind == "Template" && b_kind == "Template" => {
                let mut parts = a.template_parts()?;
                parts.extend(b.template_parts()?);
                self.template(&V::tuple(parts))
            }
            ("+", Some(Obj::Str(x)), Some(Obj::Str(y))) => Ok(V::str(format!("{x}{y}"))),
            ("+", Some(Obj::Bytes(_) | Obj::ByteArray(_)), _) if b.is_buffer() => {
                let mut data = methods::binary::bytes_data(a)?;
                data.extend(methods::binary::bytes_data(b)?);
                Ok(V::binary_data(
                    matches!(a.obj(), Some(Obj::ByteArray(_))),
                    data,
                ))
            }
            ("+", Some(Obj::List(x)), Some(Obj::List(y))) => {
                Ok(V::list([&x.borrow()[..], &y.borrow()[..]].concat()))
            }
            ("+", Some(Obj::Tuple(x)), Some(Obj::Tuple(y))) => {
                Ok(V::tuple([&x[..], &y[..]].concat()))
            }
            ("+", _, _)
                if matches!(
                    a.type_name().as_ref(),
                    "str" | "tuple" | "list" | "Template"
                ) =>
            {
                fn label(v: &V) -> String {
                    match v.type_name().as_ref() {
                        "Template" | "Interpolation" => {
                            format!("string.templatelib.{}", v.type_name())
                        }
                        other => other.to_owned(),
                    }
                }
                let left = label(a);
                Err(ty(format!(
                    "can only concatenate {left} (not \"{}\") to {left}",
                    label(b)
                )))
            }
            (
                "*",
                Some(
                    Obj::Str(_) | Obj::Bytes(_) | Obj::ByteArray(_) | Obj::List(_) | Obj::Tuple(_),
                ),
                _,
            ) => {
                let n = self.index(b)?;
                self.repeat(a, n)
            }
            (
                "*",
                _,
                Some(
                    Obj::Str(_) | Obj::Bytes(_) | Obj::ByteArray(_) | Obj::List(_) | Obj::Tuple(_),
                ),
            ) => {
                let n = self.index(a)?;
                self.repeat(b, n)
            }
            ("%", Some(Obj::Str(s)), _) => self.percent(s, b).map(V::str),
            ("%", Some(Obj::Bytes(_) | Obj::ByteArray(_)), _) => self.byte_percent(a, b),
            ("|" | "&" | "-" | "^", _, _) if a.set_view() || b.set_view() => self.view_op(op, a, b),
            ("|" | "&" | "-" | "^", _, _) if a.is_set() && b.is_set() => self.set_op(op, a, b),
            ("|", _, _) if a.is_dict() && b.is_dict() => {
                if a.frozen() {
                    if b.map()?.len() == 0 {
                        return Ok(a.clone());
                    }
                    if b.frozen() && a.map()?.len() == 0 {
                        return Ok(b.clone());
                    }
                }
                let d = V::new(Obj::Dict(Box::default(), a.frozen()));
                self.update(&d, a, false)?;
                self.update(&d, b, false)?;
                Ok(d)
            }
            ("|", _, _) if a.type_name() == "UnionType" || b.type_name() == "UnionType" => {
                self.union_type(a, b)
            }
            ("|", _, _)
                if (a.type_name() == "TypeVar" && b.text().is_some())
                    || (a.text().is_some() && b.type_name() == "TypeVar") =>
            {
                self.union_type(a, b)
            }
            ("|", _, _)
                if (a.type_expression() && (b.type_expression() || b.is_none()))
                    || (a.is_none() && b.type_expression()) =>
            {
                self.union_type(a, b)
            }
            _ if in_place => Err(bad_op(&format!("{op}="), a, b)),
            _ => Err(bad_op(op, a, b)),
        }
    }
    fn view_op(&mut self, op: &str, a: &V, b: &V) -> Py {
        let result = V::set(false);
        if op == "&" {
            let (view, other) = if a.set_view() { (a, b) } else { (b, a) };
            let it = self.iter(other)?;
            while let Some(item) = self.next(&it)? {
                if self.contains(view, &item)? {
                    self.put_item(&result, &item, &V::NONE)?;
                }
            }
        } else if op == "^"
            && matches!(
                (a.obj(), b.obj()),
                (
                    Some(Obj::View(_, View::Items, _)),
                    Some(Obj::View(_, View::Items, _))
                )
            )
        {
            // Equal values in two item views need not themselves be hashable.
            for (left, right) in [(a, b), (b, a)] {
                let it = self.iter(left)?;
                while let Some(item) = self.next(&it)? {
                    if !self.contains(right, &item)? {
                        self.put_item(&result, &item, &V::NONE)?;
                    }
                }
            }
        } else {
            self.update(&result, a, false)?;
            if op == "|" {
                self.update(&result, b, false)?;
            } else {
                let other = V::set(false);
                self.update(&other, b, false)?;
                return self.set_op(op, &result, &other);
            }
        }
        Ok(result)
    }
    pub fn set_op(&mut self, op: &str, a: &V, b: &V) -> Py {
        let result = V::set(a.frozen());
        let out = result.map()?;
        if op == "|" {
            self.update(&result, a, false)?;
            self.update(&result, b, false)?;
            return Ok(result);
        }
        let left = a.map()?;
        let right = b.map()?;
        for (key, k, _) in left.known_entries() {
            let resolved = self.resolve_key(right, &k, key.clone())?;
            if right.pairs.borrow().contains_key(&resolved) == (op == "&") {
                out.put(key, k, V::NONE)
            }
        }
        if op == "^" {
            for (key, k, _) in right.known_entries() {
                let resolved = self.resolve_key(left, &k, key.clone())?;
                if !left.pairs.borrow().contains_key(&resolved) {
                    out.put(key, k, V::NONE)
                }
            }
        }
        Ok(result)
    }
}
