use super::*;

fn nearest(n: &BigInt, d: &BigInt) -> BigInt {
    let (mut q, r) = n.div_mod_floor(d);
    let twice = r << 1usize;
    if twice > *d || twice == *d && q.is_odd() {
        q += 1
    }
    q
}
fn round_decimal(x: f64, places: i64) -> Py {
    if !x.is_finite() || x == 0.0 || places > 323 {
        return Ok(V::float(x));
    }
    if places < -308 {
        return Ok(V::float(0.0f64.copysign(x)));
    }
    // The exact binary rational is rounded in decimal before converting back
    // to f64. Scaling a rounded f64 first would turn 2.675 into a false tie.
    let bits = x.abs().to_bits();
    let exponent = ((bits >> 52) & 2047) as i32;
    let mantissa = (bits & ((1u64 << 52) - 1)) | if exponent == 0 { 0 } else { 1u64 << 52 };
    let power = exponent.max(1) - 1075;
    let numerator = BigInt::from(mantissa) << power.max(0) as usize;
    let denominator = BigInt::one() << (-power).max(0) as usize;
    let decimal = BigInt::from(10u8).pow(places.unsigned_abs() as u32);
    let result = if places >= 0 {
        true_div(&nearest(&(numerator * &decimal), &denominator), &decimal)?
    } else {
        true_div(
            &(nearest(&numerator, &(denominator * &decimal)) * decimal),
            &BigInt::one(),
        )?
    };
    Ok(V::float(result.as_f64()?.copysign(x)))
}

impl Vm {
    pub fn round_number(&mut self, args: &[V], kw: &Kw) -> Py {
        let [number, digits] = named("round", args, kw, ["number", "ndigits"], 1)?;
        let number = number.unwrap();
        let digits = digits.filter(|x| !x.is_none());
        if number.is_user()
            && let Some(f) = self.special(number, "__round__")?
        {
            return match digits {
                Some(v) => self.call1(&f, v),
                None => self.call0(&f),
            };
        }
        let a = number.storage();
        let places = if let Some(v) = digits {
            let n = self.index_integer(v)?;
            n.to_i64()
                .unwrap_or(if n.is_negative() { i64::MIN } else { i64::MAX })
        } else {
            0
        };
        if let Some(n) = a.integer() {
            if places >= 0 {
                return Ok(V::big(n));
            }
            if places < -(n.bits() as i64) - 1 {
                return Ok(V::int(0));
            }
            let scale = BigInt::from(10).pow((-places) as u32);
            return Ok(V::big(nearest(&n, &scale) * scale));
        }
        if !a.is_float() {
            return Err(ty(format!(
                "type {} doesn't define __round__ method",
                a.type_name()
            )));
        }
        let f = a.as_f64()?;
        if digits.is_some() {
            return round_decimal(f, places);
        }
        BigInt::from_f64(f.round_ties_even())
            .map(V::big)
            .ok_or_else(|| {
                if f.is_nan() {
                    value_error("cannot convert float NaN to integer")
                } else {
                    overflow("cannot convert float infinity to integer")
                }
            })
    }
    pub fn power(&mut self, args: &[V], kw: &Kw) -> Py {
        let [a, b, modulus] = named("pow", args, kw, ["base", "exp", "mod"], 2)?;
        let (a, b) = (a.unwrap(), b.unwrap());
        let Some(m) = modulus.filter(|m| !m.is_none()) else {
            return self.binary("**", a, b);
        };
        let (ta, tb, tm) = (a.proxy_value()?, b.proxy_value()?, m.proxy_value()?);
        let (a, b, m) = (
            ta.as_ref().unwrap_or(a),
            tb.as_ref().unwrap_or(b),
            tm.as_ref().unwrap_or(m),
        );
        if (a.is_user() || b.is_user() || a.class_name().is_some() || b.class_name().is_some())
            && let Some(x) = self.dispatch_binary(a, b, "__pow__", "__rpow__", false, Some(m))?
        {
            return Ok(x);
        }
        let (Some(mut x), Some(y), Some(n)) = (
            a.storage().integer(),
            b.storage().integer(),
            m.storage().integer(),
        ) else {
            if [a, b, m]
                .iter()
                .any(|v| matches!(v.storage().obj(), Some(Obj::Complex(..))))
            {
                return Err(value_error("complex modulo"));
            }
            if [a, b, m].iter().any(|v| v.storage().is_float()) {
                return Err(ty(
                    "pow() 3rd argument not allowed unless all arguments are integers",
                ));
            }
            return Err(ty(format!(
                "unsupported operand type(s) for ** or pow(): '{}', '{}', '{}'",
                a.type_name(),
                b.type_name(),
                m.type_name()
            )));
        };
        if n.is_zero() {
            return Err(value_error("pow() 3rd argument cannot be 0"));
        }
        if n.abs().is_one() {
            return Ok(V::int(0));
        }
        if y.is_negative() {
            x = x
                .modinv(&n)
                .ok_or_else(|| value_error("base is not invertible for the given modulus"))?
        }
        Ok(V::big(x.modpow(&y.abs(), &n)))
    }
    pub fn divmod_pair(&mut self, a: &V, b: &V) -> Py {
        if (a.is_user() || b.is_user() || a.class_name().is_some() || b.class_name().is_some())
            && let Some(v) = self.dispatch_pair(a, b, "__divmod__", "__rdivmod__", false)?
        {
            return Ok(v);
        }
        let (x, y) = (a.storage(), b.storage());
        if let (Some(x), Some(y)) = (x.integer(), y.integer()) {
            if y.is_zero() {
                return Err(zero_div("integer division by zero"));
            }
            let (q, r) = x.div_mod_floor(&y);
            return Ok(V::tuple(vec![V::big(q), V::big(r)]));
        }
        if x.is_num() && y.is_num() {
            let (x, y) = (x.as_f64()?, y.as_f64()?);
            if y == 0.0 {
                return Err(zero_div("float division by zero"));
            }
            let (q, r) = float_divmod(x, y);
            return Ok(V::tuple(vec![V::float(q), V::float(r)]));
        }
        Err(bad_op("divmod()", a, b))
    }
}

#[derive(Default)]
struct Total {
    high: f64,
    low: f64,
}
impl Total {
    fn add(&mut self, x: f64) {
        let s = self.high + x;
        self.low += if self.high.abs() >= x.abs() {
            (self.high - s) + x
        } else {
            (x - s) + self.high
        };
        self.high = s;
    }
    fn value(&self) -> f64 {
        if self.low != 0.0 && self.low.is_finite() {
            self.high + self.low
        } else {
            self.high
        }
    }
}
impl Vm {
    pub fn sum_values(&mut self, seq: &V, mut sum: V) -> Py {
        if matches!(
            sum.storage().obj(),
            Some(Obj::Str(_) | Obj::Bytes(_) | Obj::ByteArray(_))
        ) {
            return Err(ty("sum() cannot concatenate strings or bytes"));
        }
        let it = self.iter(seq)?;
        let mut pending = self.next(&it)?;
        while let Some(item) = pending.take() {
            if (sum.is_float() || matches!(sum.obj(), Some(Obj::Complex(..))))
                && (item.is_num() || matches!(item.obj(), Some(Obj::Complex(..))))
            {
                let mut complex = matches!(sum.obj(), Some(Obj::Complex(..)));
                let (a, b) = pair(&sum)?;
                let mut re = Total { high: a, low: 0.0 };
                let mut im = Total { high: b, low: 0.0 };
                pending = Some(item);
                while let Some(x) = &pending {
                    if let Some(Obj::Complex(a, b)) = x.obj() {
                        re.add(*a);
                        if complex {
                            im.add(*b)
                        } else {
                            im.high = *b;
                            complex = true;
                        }
                    } else if x.is_num() {
                        re.add(x.as_f64()?);
                    } else {
                        break;
                    }
                    pending = self.next(&it)?;
                }
                sum = if complex {
                    V::complex(re.value(), im.value())
                } else {
                    V::float(re.value())
                };
            } else {
                sum = self.binary("+", &sum, &item)?;
                pending = self.next(&it)?;
            }
        }
        Ok(sum)
    }
}
