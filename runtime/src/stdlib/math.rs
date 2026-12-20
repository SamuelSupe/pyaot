use super::*;
use num_integer::Integer;
use std::f64::consts::{E, PI, TAU};

pub const INTEGER: &str = "isqrt factorial comb perm gcd lcm";
pub fn init(attrs: &V) {
    for (k, x) in [
        ("pi", PI),
        ("tau", TAU),
        ("e", E),
        ("inf", f64::INFINITY),
        ("nan", f64::NAN),
    ] {
        attrs.put(k, V::float(x));
    }
    export(
        attrs,
        "math",
        "ceil floor trunc prod fsum sumprod dist hypot isclose \
        isnan isfinite isinf isnormal issubnormal signbit fmin fmax fabs copysign fmod remainder pow sqrt cbrt exp expm1 exp2 log log2 log10 log1p \
        sin cos tan asin acos atan atan2 degrees radians sinh cosh tanh asinh acosh atanh modf frexp ldexp \
        gamma lgamma erf erfc nextafter ulp fma",
    );
}
#[link(name = "m")]
unsafe extern "C" {
    fn atanh(x: f64) -> f64;
    fn erf(x: f64) -> f64;
    fn erfc(x: f64) -> f64;
    fn tgamma(x: f64) -> f64;
    fn lgamma(x: f64) -> f64;
    fn frexp(x: f64, p: *mut i32) -> f64;
    fn ldexp(x: f64, n: i32) -> f64;
    fn remainder(x: f64, y: f64) -> f64;
}
fn domain() -> V {
    value_error("math domain error")
}
fn range() -> V {
    overflow("math range error")
}
fn integer(v: &V) -> Py<BigInt> {
    v.integer().ok_or_else(|| {
        ty(format!(
            "'{}' object cannot be interpreted as an integer",
            v.type_name()
        ))
    })
}
fn count(v: &V) -> Py<usize> {
    let n = integer(v)?;
    if n.is_negative() {
        return Err(value_error("expected a non-negative integer"));
    }
    n.to_usize().ok_or_else(|| overflow("integer too large"))
}
fn accurate_sum(vm: &mut Vm, xs: &V) -> Py<f64> {
    let mut partials: Vec<f64> = vec![];
    let mut special = 0.0;
    let mut inf = 0.0;
    let it = vm.iter(xs)?;
    while let Some(v) = vm.next(&it)? {
        let mut x = vm.real(&v)?;
        if !x.is_finite() {
            if x.is_infinite() {
                inf += x
            }
            special += x;
            continue;
        }
        let mut i = 0;
        for j in 0..partials.len() {
            let mut y = partials[j];
            if x.abs() < y.abs() {
                std::mem::swap(&mut x, &mut y);
            }
            let hi = x + y;
            let lo = y - (hi - x);
            if lo != 0.0 {
                partials[i] = lo;
                i += 1;
            }
            x = hi;
        }
        if !x.is_finite() {
            return Err(overflow("intermediate overflow in fsum"));
        }
        partials.truncate(i);
        if x != 0.0 {
            partials.push(x)
        }
    }
    if inf.is_nan() {
        return Err(value_error("-inf + inf in fsum"));
    }
    if !special.is_finite() {
        return Ok(special);
    }
    let mut acc = 0.0;
    while let Some(p) = partials.pop() {
        let next = acc + p;
        let rem = p - (next - acc);
        acc = next;
        if rem != 0.0 {
            if partials.last().is_some_and(|x| x.signum() == rem.signum()) {
                let adjusted = acc + rem * 2.0;
                if adjusted - acc == rem * 2.0 {
                    acc = adjusted
                }
            }
            break;
        }
    }
    Ok(acc)
}
fn log(vm: &mut Vm, v: &V, base: &str) -> Py<f64> {
    let f = |x: f64| match base {
        "log2" => x.log2(),
        "log10" => x.log10(),
        _ => x.ln(),
    };
    let as_int = |n: BigInt| -> Py<f64> {
        if n <= BigInt::zero() {
            return Err(value_error("expected a positive input"));
        }
        if let Some(x) = n.to_f64().filter(|x| x.is_finite()) {
            return Ok(f(x));
        }
        let exp = n.bits() - 53;
        let high = (&n >> exp).to_f64().unwrap();
        Ok(f(high) + exp as f64 * f(2.0))
    };
    if let Some(n) = v.storage().integer() {
        return as_int(n);
    }
    let x = match vm.real(v) {
        Err(e) if e.is_err("OverflowError") && vm.special(v, "__index__")?.is_some() => {
            return as_int(vm.index_integer(v)?);
        }
        other => other?,
    };
    if x <= 0.0 {
        return Err(input_error("expected a positive input", x));
    }
    Ok(f(x))
}
fn input_error(expected: &str, x: f64) -> V {
    value_error(format!("{expected}, got {}", convert::float_text(x)))
}

// Adapted from PSF Python 3.15.3 mathmodule.c vector_norm. The high
// accumulator stays >= 1, so FastTwoSum is exact for each scaled square.
// Keep the product and sum residuals separate until the final correction.
fn norm(values: &mut [f64]) -> f64 {
    let largest = values.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    if largest.is_infinite() {
        return largest;
    }
    if values.iter().any(|x| x.is_nan()) {
        return f64::NAN;
    }
    if largest == 0.0 || values.len() <= 1 {
        return largest;
    }
    let mut exp = 0;
    // SAFETY: the pointer is a local output argument of the C99 function.
    unsafe {
        frexp(largest, &mut exp);
    }
    if exp < -1023 {
        for x in &mut *values {
            *x /= f64::MIN_POSITIVE;
        }
        return f64::MIN_POSITIVE * norm(values);
    }
    // SAFETY: scalar C99 function, finite arguments.
    let scale = unsafe { ldexp(1.0, -exp) };
    let mut sum = 1.0;
    let mut low = 0.0;
    let mut rounding = 0.0;
    for &v in values.iter() {
        let x = v * scale;
        let square = x * x;
        let next = sum + square;
        low += x.mul_add(x, -square);
        rounding += square - (next - sum);
        sum = next;
    }
    let root = f64::sqrt((sum - 1.0) + (low + rounding));
    let square = -root * root;
    let next = sum + square;
    low += (-root).mul_add(root, -square);
    rounding += square - (next - sum);
    let error = (next - 1.0) + (low + rounding);
    (root + error / (2.0 * root)) / scale
}
fn advance(x: f64, y: f64, steps: u64) -> f64 {
    if steps == 0 || x.is_nan() {
        return x;
    }
    if x == y || y.is_nan() {
        return y;
    }
    let index = |x: f64| {
        let n = x.abs().to_bits() as i128;
        if x.is_sign_negative() { -n } else { n }
    };
    let a = index(x);
    let b = index(y);
    let count = i128::from(steps).min((b - a).abs());
    let i = a + count * (b - a).signum();
    let mag = f64::from_bits(i.unsigned_abs() as u64);
    if i < 0 || i == 0 && x < 0.0 {
        -mag
    } else {
        mag
    }
}
impl Vm {
    pub fn math_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        keywords(
            n,
            kw,
            match n {
                "prod" => &["start"][..],
                "isclose" => &["rel_tol", "abs_tol"],
                "nextafter" => &["steps"],
                _ => &[],
            },
        )?;
        let (min, max) = match n {
            "hypot" | "gcd" | "lcm" => (0, usize::MAX),
            "log" | "perm" => (1, 2),
            "fma" => (3, 3),
            "dist" | "fmax" | "fmin" | "comb" | "isclose" | "atan2" | "pow" | "fmod"
            | "copysign" | "remainder" | "sumprod" | "ldexp" | "nextafter" => (2, 2),
            _ => (1, 1),
        };
        arity(n, args, min, max)?;
        match n {
            "gcd" | "lcm" => {
                let mut ret = if n == "gcd" {
                    BigInt::zero()
                } else {
                    BigInt::one()
                };
                for v in args {
                    let k = self.index_integer(v)?;
                    ret = if n == "gcd" { ret.gcd(&k) } else { ret.lcm(&k) };
                }
                return Ok(V::big(ret));
            }
            "factorial" | "comb" | "perm" => {
                let a = self.index_integer(&args[0])?;
                if a.is_negative() {
                    return Err(value_error("expected a non-negative integer"));
                }
                let mut k = if args.len() == 1 || args[1].is_none() && n == "perm" {
                    a.clone()
                } else {
                    self.index_integer(&args[1])?
                };
                if k.is_negative() {
                    return Err(value_error("expected a non-negative integer"));
                }
                if k > a {
                    return Ok(V::int(0));
                }
                if n == "comb" {
                    let other = &a - &k;
                    k = k.min(other);
                }
                let times = count(&V::big(k))?;
                if times > 10_000_000 {
                    return Err(overflow("result too large"));
                }
                let mut ret = BigInt::one();
                for i in 0..times {
                    ret *= &a - i;
                    if n == "comb" {
                        ret /= i + 1;
                    }
                }
                return Ok(V::big(ret));
            }
            "isqrt" => {
                let a = self.index_integer(&args[0])?;
                if a.is_negative() {
                    return Err(value_error("isqrt() argument must be nonnegative"));
                }
                return Ok(V::big(a.sqrt()));
            }
            "prod" => {
                let mut result = kw.get("start").cloned().unwrap_or_else(|| V::int(1));
                let it = self.iter(&args[0])?;
                while let Some(v) = self.next(&it)? {
                    result = self.binary("*", &result, &v)?;
                }
                return Ok(result);
            }
            "fsum" => return Ok(V::float(accurate_sum(self, &args[0])?)),
            "hypot" => {
                let mut coords = args.iter().map(|v| self.real(v)).collect::<Py<Vec<_>>>()?;
                return Ok(V::float(norm(&mut coords)));
            }
            "dist" => {
                let a = self.collect_iter(&args[0])?;
                let b = self.collect_iter(&args[1])?;
                if a.len() != b.len() {
                    return Err(value_error(
                        "both points must have the same number of dimensions",
                    ));
                }
                let mut diffs = Vec::with_capacity(a.len());
                for (x, y) in a.iter().zip(&b) {
                    diffs.push(self.real(x)? - self.real(y)?);
                }
                return Ok(V::float(norm(&mut diffs)));
            }
            "sumprod" => {
                let first = self.iter(&args[0])?;
                let second = self.iter(&args[1])?;
                let mut sum = V::int(0);
                loop {
                    match (self.next(&first)?, self.next(&second)?) {
                        (Some(x), Some(y)) => {
                            let prod = self.binary("*", &x, &y)?;
                            sum = self.binary("+", &sum, &prod)?;
                        }
                        (None, None) => return Ok(sum),
                        _ => return Err(value_error("inputs are not the same length")),
                    }
                }
            }
            "floor" | "ceil" | "trunc" => {
                if let Some(i) = args[0].integer() {
                    return Ok(V::big(i));
                }
                if let Some(method) = self.special(&args[0], &format!("__{n}__"))? {
                    return self.call0(&method);
                }
                if n == "trunc" && !args[0].storage().is_num() {
                    return Err(ty(format!(
                        "type {} doesn't define __trunc__ method",
                        args[0].type_name()
                    )));
                }
                let x = self.real(&args[0])?;
                if x.is_infinite() {
                    return Err(overflow("cannot convert float infinity to integer"));
                }
                let k = match n {
                    "floor" => x.floor(),
                    "ceil" => x.ceil(),
                    _ => x.trunc(),
                };
                return BigInt::from_f64(k)
                    .map(V::big)
                    .ok_or_else(|| value_error("cannot convert float NaN to integer"));
            }
            "log" | "log2" | "log10" => {
                let mut x = log(self, &args[0], n)?;
                if args.len() > 1 {
                    let base = log(self, &args[1], n)?;
                    if base == 0.0 {
                        return Err(err("ZeroDivisionError", "float division by zero"));
                    }
                    x /= base;
                }
                return Ok(V::float(x));
            }
            _ => {}
        }
        let x = self.real(&args[0])?;
        let y = if args.len() >= 2 && n != "ldexp" {
            self.real(&args[1])?
        } else {
            0.0
        };
        let y2 = match n {
            "sqrt" if x < 0.0 => return Err(input_error("expected a nonnegative input", x)),
            "asin" | "acos" if x.abs() > 1.0 => {
                return Err(input_error("expected a number in range from -1 up to 1", x));
            }
            "acosh" if x < 1.0 => {
                return Err(input_error("expected argument value not less than 1", x));
            }
            "sin" | "cos" | "tan" if x.is_infinite() => {
                return Err(input_error("expected a finite input", x));
            }
            "isnormal" => return Ok(V::bool(x.is_normal())),
            "issubnormal" => return Ok(V::bool(x.is_subnormal())),
            "signbit" => return Ok(V::bool(x.is_sign_negative())),
            "fmin" => {
                return Ok(V::float(if x == 0.0 && y == 0.0 {
                    f64::from_bits(x.to_bits() | y.to_bits())
                } else {
                    x.min(y)
                }));
            }
            "fmax" => {
                return Ok(V::float(if x == 0.0 && y == 0.0 {
                    f64::from_bits(x.to_bits() & y.to_bits())
                } else {
                    x.max(y)
                }));
            }
            "sqrt" => x.sqrt(),
            "cbrt" => x.cbrt(),
            "fabs" => x.abs(),
            "copysign" => return Ok(V::float(x.copysign(y))),
            "isnan" => return Ok(V::bool(x.is_nan())),
            "isinf" => return Ok(V::bool(x.is_infinite())),
            "isfinite" => return Ok(V::bool(x.is_finite())),
            "log1p" if x <= -1.0 => return Err(input_error("expected argument value > -1", x)),
            "log1p" => x.ln_1p(),
            "exp" => x.exp(),
            "exp2" => x.exp2(),
            "expm1" => x.exp_m1(),
            "sin" => x.sin(),
            "cos" => x.cos(),
            "tan" => x.tan(),
            "asin" => x.asin(),
            "acos" => x.acos(),
            "atan" => x.atan(),
            "atan2" => x.atan2(y),
            "sinh" => x.sinh(),
            "cosh" => x.cosh(),
            "tanh" => x.tanh(),
            "asinh" => x.asinh(),
            "acosh" => x.acosh(),
            "atanh" if x.abs() >= 1.0 => {
                return Err(input_error("expected a number between -1 and 1", x));
            }
            // SAFETY: scalar C99 atanh retains accuracy close to -1.
            "atanh" => unsafe { atanh(x) },
            "radians" => return Ok(V::float(x * (PI / 180.0))),
            "degrees" => return Ok(V::float(x * (180.0 / PI))),
            "pow" if x == 0.0 && y < 0.0 && y.is_finite() => return Err(domain()),
            "pow" => x.powf(y),
            "fmod" => x % y,
            "modf" => {
                let v = if x.is_infinite() {
                    0.0f64.copysign(x)
                } else {
                    x.fract().copysign(x)
                };
                return Ok(V::tuple(vec![V::float(v), V::float(x.trunc())]));
            }
            "isclose" => {
                let rel = kw
                    .get("rel_tol")
                    .map(|v| self.real(v))
                    .transpose()?
                    .unwrap_or(1e-9);
                let abs = kw
                    .get("abs_tol")
                    .map(|v| self.real(v))
                    .transpose()?
                    .unwrap_or(0.0);
                if rel < 0.0 || abs < 0.0 {
                    return Err(value_error("tolerances must be non-negative"));
                }
                return Ok(V::bool(
                    x == y
                        || x.is_finite()
                            && y.is_finite()
                            && (x - y).abs() <= abs.max(rel * x.abs().max(y.abs())),
                ));
            }
            "fma" => {
                let z = self.real(&args[2])?;
                let r = x.mul_add(y, z);
                if !z.is_finite() && (!r.is_nan() || z.is_nan()) {
                    return Ok(V::float(r));
                }
                r
            }
            "nextafter" => {
                let steps = match kw.get("steps") {
                    Some(v) if !v.is_none() => {
                        let n = self.index_integer(v)?;
                        if n.is_negative() {
                            return Err(value_error("steps must be a non-negative integer"));
                        }
                        n.to_usize().unwrap_or(usize::MAX)
                    }
                    _ => 1,
                };
                return Ok(V::float(advance(x, y, steps as u64)));
            }
            "ulp" => {
                let v = x.abs();
                return Ok(V::float(if !v.is_finite() {
                    v
                } else if v == f64::MAX {
                    v - v.next_down()
                } else {
                    v.next_up() - v
                }));
            }
            "gamma" | "lgamma"
                if x <= 0.0 && (x.fract() == 0.0 || n == "gamma" && x.is_infinite()) =>
            {
                return Err(input_error("expected a noninteger or positive integer", x));
            }
            // SAFETY: these are the scalar C99 libm functions. The one output
            // pointer passed to frexp references an initialized, local i32.
            "gamma" => unsafe { tgamma(x) },
            "lgamma" => unsafe { lgamma(x) },
            "erf" => unsafe { erf(x) },
            "erfc" => unsafe { erfc(x) },
            "remainder" => unsafe { remainder(x, y) },
            "frexp" => {
                let mut e = 0i32;
                let m = unsafe { frexp(x, &mut e) };
                return Ok(V::tuple(vec![V::float(m), V::int(e.into())]));
            }
            "ldexp" => {
                let n = self.index_integer(&args[1])?;
                let e = n
                    .to_i32()
                    .unwrap_or(if n.is_negative() { i32::MIN } else { i32::MAX });
                unsafe { ldexp(x, e) }
            }
            _ => return Err(unsupported(format!("math.{n}"))),
        };
        if y2.is_nan() && !x.is_nan() && !y.is_nan() {
            return Err(domain());
        }
        if y2.is_infinite() && x.is_finite() && y.is_finite() {
            return Err(range());
        }
        Ok(V::float(y2))
    }
}
