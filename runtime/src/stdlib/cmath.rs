//! Complex elementary functions adapted to Rust from the numerical algorithms
//! in CPython 3.15.3 Modules/cmathmodule.c. See the bundled PSF license.
use super::*;
use std::f64::consts::{E, FRAC_PI_2, LN_2, LN_10, PI, TAU};
mod special;

type Pair = (f64, f64);
const LARGE: f64 = f64::MAX / 4.0;
const SCALE: f64 = (1u64 << 53) as f64;

pub fn init(attrs: &V) {
    for (name, v) in [
        ("e", E),
        ("pi", PI),
        ("tau", TAU),
        ("nan", f64::NAN),
        ("inf", f64::INFINITY),
    ] {
        attrs.put(name, V::float(v));
    }
    attrs.put("infj", V::complex(0., f64::INFINITY));
    attrs.put("nanj", V::complex(0., f64::NAN));
    export(
        attrs,
        "cmath",
        "acos acosh asin asinh atan atanh cos cosh exp log log10 sin sinh sqrt tan tanh phase polar rect isclose isfinite isinf isnan",
    );
}

fn domain() -> V {
    value_error("math domain error")
}
fn range() -> V {
    overflow("math range error")
}
fn magnitude((x, y): Pair) -> f64 {
    x.hypot(y)
}
fn finite((x, y): Pair) -> bool {
    x.is_finite() && y.is_finite()
}

// Rescale before taking the hypotenuse, including the all-subnormal case.
fn sqrt(x: f64, y: f64) -> Pair {
    if x == 0. && y == 0. {
        return (0., y);
    }
    let (a, b) = (x.abs(), y.abs());
    let s = if a.max(b) < f64::MIN_POSITIVE {
        (a * SCALE + (a * SCALE).hypot(b * SCALE)).sqrt() / ((1u64 << 27) as f64)
    } else {
        2. * (a / 8. + (a / 8.).hypot(b / 8.)).sqrt()
    };
    let d = b / (2. * s);
    if x >= 0. {
        (s, d.copysign(y))
    } else {
        (d, s.copysign(y))
    }
}
fn log(x: f64, y: f64) -> Pair {
    let a = x.abs().max(y.abs());
    let b = x.abs().min(y.abs());
    let re = if a > LARGE {
        (a / 2.).hypot(b / 2.).ln() + LN_2
    } else if a < f64::MIN_POSITIVE {
        (a * SCALE).hypot(b * SCALE).ln() - 53. * LN_2
    } else {
        let h = a.hypot(b);
        // Near the unit circle the low bits disappear from ln(hypot()).
        if (0.71..=1.73).contains(&h) {
            ((a - 1.) * (a + 1.) + b * b).ln_1p() / 2.
        } else {
            h.ln()
        }
    };
    (re, y.atan2(x))
}
fn inverse(op: &str, x: f64, y: f64) -> Pair {
    if x.abs().max(y.abs()) > LARGE {
        let r = (x / 2.).hypot(y / 2.).ln() + 2. * LN_2;
        return match op {
            "acos" => (y.abs().atan2(x), -r.copysign(y)),
            "acosh" => (r, y.atan2(x)),
            _ => (r.copysign(x), y.atan2(x.abs())),
        };
    }
    match op {
        "acos" => {
            let (a, b) = sqrt(1. - x, -y);
            let (c, d) = sqrt(1. + x, y);
            (2. * a.atan2(c), (c * b - d * a).asinh())
        }
        "acosh" => {
            let (a, b) = sqrt(x - 1., y);
            let (c, d) = sqrt(x + 1., y);
            ((a * c + b * d).asinh(), 2. * b.atan2(c))
        }
        _ => {
            let (a, b) = sqrt(1. + y, -x);
            let (c, d) = sqrt(1. - y, x);
            ((a * d - c * b).asinh(), y.atan2(a * c - b * d))
        }
    }
}
fn atanh(x: f64, y: f64) -> Py<Pair> {
    if x < 0. {
        let (a, b) = atanh(-x, -y)?;
        return Ok((-a, -b));
    }
    let ay = y.abs();
    if x.max(ay) > LARGE.sqrt() {
        let h = (x / 2.).hypot(y / 2.);
        Ok((x / 4. / h / h, FRAC_PI_2.copysign(y)))
    } else if x == 1. && ay < f64::MIN_POSITIVE.sqrt() {
        if ay == 0. {
            return Err(domain());
        }
        Ok((
            -(ay.sqrt() / ay.hypot(2.).sqrt()).ln(),
            (2.0f64.atan2(-ay) / 2.).copysign(y),
        ))
    } else {
        Ok((
            (4. * x / ((1. - x) * (1. - x) + ay * ay)).ln_1p() / 4.,
            -(-2. * y).atan2((1. - x) * (1. + x) - ay * ay) / 2.,
        ))
    }
}
fn nonfinite(op: &str, x: f64, y: f64) -> Py<Pair> {
    if y.is_infinite()
        && match op {
            "cosh" | "sinh" => !x.is_nan(),
            "exp" => x.is_finite() || x == f64::INFINITY,
            "tanh" => x.is_finite(),
            "rect" => x != 0. && !x.is_nan(),
            _ => false,
        }
    {
        return Err(domain());
    }
    if x.is_infinite() && y.is_finite() && y != 0. {
        let (s, c) = (y.sin(), y.cos());
        let sign = 1.0f64.copysign(x);
        match op {
            "exp" => {
                let factor = if x < 0. { 0. } else { x };
                return Ok((factor.copysign(c), factor.copysign(s)));
            }
            "rect" => return Ok((x * c, x * s)),
            "sinh" => return Ok((x * c, x.abs() * s)),
            "cosh" => return Ok((x.abs() * c, x * s)),
            "tanh" => return Ok((sign, 0.0f64.copysign(2. * s * c))),
            _ => {}
        }
    }
    Ok(special::get(op, x, y))
}
fn compute(op: &str, x: f64, y: f64) -> Py<Pair> {
    match op {
        "cos" => return compute("cosh", -y, x),
        "sin" | "tan" | "asin" | "atan" => {
            let f = match op {
                "sin" => "sinh",
                "tan" => "tanh",
                "asin" => "asinh",
                _ => "atanh",
            };
            let (a, b) = compute(f, -y, x)?;
            return Ok((b, -a));
        }
        "log10" => {
            let (a, b) = compute("log", x, y)?;
            return Ok((a / LN_10, b / LN_10));
        }
        _ => {}
    }
    if !finite((x, y)) {
        return nonfinite(op, x, y);
    }
    let value = match op {
        "sqrt" => sqrt(x, y),
        "acos" | "acosh" | "asinh" => inverse(op, x, y),
        "atanh" => return atanh(x, y),
        "log" => {
            if x == 0. && y == 0. {
                return Err(domain());
            }
            log(x, y)
        }
        "exp" => {
            let (r, scale) = if x > LARGE.ln() {
                ((x - 1.).exp(), E)
            } else {
                (x.exp(), 1.)
            };
            (r * y.cos() * scale, r * y.sin() * scale)
        }
        "rect" => (x * y.cos(), x * y.sin()),
        "sinh" | "cosh" => {
            let (r, scale) = if x.abs() > LARGE.ln() {
                (x - 1.0f64.copysign(x), E)
            } else {
                (x, 1.)
            };
            let (a, b) = if op == "sinh" {
                (r.sinh(), r.cosh())
            } else {
                (r.cosh(), r.sinh())
            };
            (y.cos() * a * scale, y.sin() * b * scale)
        }
        "tanh" if x.abs() > LARGE.ln() => (
            1.0f64.copysign(x),
            4. * y.sin() * y.cos() * (-2. * x.abs()).exp(),
        ),
        "tanh" => {
            let (a, b, c) = (x.tanh(), y.tan(), 1. / x.cosh());
            let d = 1. + (a * b) * (a * b);
            (a * (1. + b * b) / d, b / d * c * c)
        }
        _ => return Err(unsupported(format!("cmath.{op}"))),
    };
    if value.0.is_infinite() || value.1.is_infinite() {
        return Err(range());
    }
    Ok(value)
}
impl Vm {
    fn cmath_arg(&mut self, arg: &V) -> Py<Pair> {
        if arg.text().is_some() {
            return Err(ty("must be real number, not str"));
        }
        let value = self.make_complex(std::slice::from_ref(arg), &Kw::new())?;
        numeric::pair(&value)
    }
    pub(super) fn cmath_call(&mut self, op: &str, args: &[V], kw: &Kw) -> Py {
        if op == "isclose" {
            keywords(op, kw, &["rel_tol", "abs_tol"])?
        } else {
            no_kw(op, kw)?
        }
        let (min, max) = match op {
            "isclose" | "rect" => (2, 2),
            "log" => (1, 2),
            _ => (1, 1),
        };
        arity(op, args, min, max)?;
        let (x, y) = if op == "rect" {
            (self.real(&args[0])?, self.real(&args[1])?)
        } else {
            self.cmath_arg(&args[0])?
        };
        let (a, b) = match op {
            "phase" => return Ok(V::float(y.atan2(x))),
            "polar" => {
                let r = x.hypot(y);
                if r.is_infinite() && finite((x, y)) {
                    return Err(range());
                }
                return Ok(V::tuple(vec![V::float(r), V::float(y.atan2(x))]));
            }
            "isfinite" => return Ok(V::bool(finite((x, y)))),
            "isinf" => return Ok(V::bool(x.is_infinite() || y.is_infinite())),
            "isnan" => return Ok(V::bool(x.is_nan() || y.is_nan())),
            "isclose" => {
                let z = self.cmath_arg(&args[1])?;
                let rel = kw
                    .get("rel_tol")
                    .map(|v| self.real(v))
                    .transpose()?
                    .unwrap_or(1e-9);
                let abs = kw
                    .get("abs_tol")
                    .map(|v| self.real(v))
                    .transpose()?
                    .unwrap_or(0.);
                if abs < 0. || rel < 0. {
                    return Err(value_error("tolerances must be non-negative"));
                }
                if (x, y) == z {
                    return Ok(V::TRUE);
                }
                if !finite((x, y)) || !finite(z) {
                    return Ok(V::FALSE);
                }
                let diff = (x - z.0).hypot(y - z.1);
                return Ok(V::bool(
                    diff <= abs || diff <= rel * magnitude(z) || diff <= rel * x.hypot(y),
                ));
            }
            "log" if args.len() == 2 => {
                let top = if x == 0. && y == 0. {
                    (f64::NEG_INFINITY, y.atan2(x))
                } else {
                    compute("log", x, y)?
                };
                let (u, v) = self.cmath_arg(&args[1])?;
                numeric::quotient(top, compute("log", u, v)?).map_err(|_| domain())?
            }
            _ => compute(op, x, y)?,
        };
        Ok(V::complex(a, b))
    }
}
