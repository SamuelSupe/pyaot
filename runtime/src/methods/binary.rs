use super::*;
pub fn bytes_data(b: &V) -> Py<Vec<u8>> {
    match b.storage().obj() {
        Some(Obj::Bytes(b)) => Ok(b.to_vec()),
        Some(Obj::ByteArray(b)) => Ok(b.borrow().clone()),
        Some(Obj::Memory(m)) => m.bytes(false),
        Some(Obj::Mapped(m)) => m.read(0, m.len()?, 1),
        _ if let Some((data, _)) = b.exported_buffer() => bytes_data(&data),
        _ => Err(ty("a bytes-like object is required")),
    }
}
impl Vm {
    pub(super) fn number_method(&mut self, o: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        if n != "to_bytes" {
            arity(n, args, 0, 0)?;
            no_kw(n, kw)?;
        }
        match n {
            "__complex__" if matches!(o.obj(), Some(Obj::Complex(..))) => Ok(o.clone()),
            "__floor__" | "__ceil__" | "__trunc__" if o.is_float() => {
                let x = o.as_f64()?;
                if x.is_nan() {
                    return Err(value_error("cannot convert float NaN to integer"));
                }
                let v = match n {
                    "__floor__" => x.floor(),
                    "__ceil__" => x.ceil(),
                    _ => x.trunc(),
                };
                BigInt::from_f64(v)
                    .map(V::big)
                    .ok_or_else(|| overflow("cannot convert float infinity to integer"))
            }
            "__floor__" | "__ceil__" | "__trunc__" if o.is_int() => {
                Ok(V::big(o.integer().unwrap()))
            }
            "bit_length" => Ok(V::int(o.integer().unwrap().bits() as i64)),
            "bit_count" => Ok(V::int(o.integer().unwrap().magnitude().count_ones() as i64)),
            "is_integer" => Ok(V::bool(o.is_int() || o.as_f64()?.fract() == 0.0)),
            "conjugate" if o.type_name() == "bool" => Ok(V::int(o.small().unwrap())),
            "conjugate" => {
                if let Some(Obj::Complex(x, y)) = o.obj() {
                    Ok(V::complex(*x, -y))
                } else {
                    Ok(o.clone())
                }
            }
            "to_bytes" => {
                arity(n, args, 0, 2)?;
                let [length, order, signed] =
                    named(n, args, kw, ["length", "byteorder", "signed"], 0)?;
                let count = length.map(|v| self.index(v)).transpose()?.unwrap_or(1);
                let order = order.map(V::as_str).transpose()?.unwrap_or("big");
                let signed = signed.map(|v| self.truth(v)).transpose()?.unwrap_or(false);
                if !matches!(order, "little" | "big") {
                    return Err(value_error("byteorder must be either 'little' or 'big'"));
                }
                if count < 0 {
                    return Err(value_error("length argument must be non-negative"));
                }
                crate::capacity::bytes_length(count as usize)?;
                let x = o.integer().unwrap();
                if !signed && x.is_negative() {
                    return Err(overflow("can't convert negative int to unsigned"));
                }
                let mut bytes = if signed {
                    x.to_signed_bytes_le()
                } else {
                    x.to_bytes_le().1
                };
                if count == 0 && x.is_zero() {
                    bytes.clear();
                }
                if bytes.len() > count as usize {
                    return Err(overflow("int too big to convert"));
                }
                bytes.py_reserve_exact(count as usize - bytes.len())?;
                bytes.resize(count as usize, if x.is_negative() { 255 } else { 0 });
                if order == "big" {
                    bytes.reverse()
                }
                Ok(V::bytes(bytes))
            }
            "as_integer_ratio" => {
                if o.is_int() {
                    return Ok(V::tuple(vec![V::big(o.integer().unwrap()), V::int(1)]));
                }
                let x = o.as_f64()?;
                if x.is_nan() {
                    return Err(value_error("cannot convert NaN to integer ratio"));
                }
                if x.is_infinite() {
                    return Err(overflow("cannot convert Infinity to integer ratio"));
                }
                let mut y = x;
                let mut p = BigInt::one();
                while y.fract() != 0.0 {
                    y *= 2.0;
                    p <<= 1;
                }
                Ok(V::tuple(vec![
                    V::big(BigInt::from_f64(y).unwrap()),
                    V::big(p),
                ]))
            }
            "hex" => {
                let x = o.as_f64()?;
                if !x.is_finite() {
                    return Ok(V::str(convert::float_text(x)));
                }
                let bits = x.to_bits();
                let prefix = if x.is_sign_negative() { "-" } else { "" };
                if x == 0.0 {
                    return Ok(V::str(format!("{prefix}0x0.0p+0")));
                }
                let exp = ((bits >> 52) & 2047) as i32;
                Ok(V::str(format!(
                    "{prefix}0x{}.{:013x}p{:+}",
                    u8::from(exp != 0),
                    bits & ((1u64 << 52) - 1),
                    exp.max(1) - 1023
                )))
            }
            _ => Err(attr_error(o, n)),
        }
    }
}
