//! Scalar layout operations shared by struct, arrays and memoryview.
//! The supported Linux targets are both little-endian LP64.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub code: u8,
    pub width: usize,
    pub big: bool,
}
impl Item {
    pub const BYTE: Self = Self {
        code: b'B',
        width: 1,
        big: false,
    };
    pub fn new(code: u8, native: bool, big: bool) -> Option<Self> {
        let width = match code {
            b'x' | b'c' | b'b' | b'B' | b'?' | b's' | b'p' => 1,
            b'h' | b'H' | b'e' => 2,
            b'i' | b'I' | b'f' => 4,
            b'l' | b'L' => {
                if native {
                    8
                } else {
                    4
                }
            }
            b'q' | b'Q' | b'd' | b'F' => 8,
            b'D' => 16,
            b'n' | b'N' | b'P' if native => 8,
            _ => return None,
        };
        Some(Self { code, width, big })
    }
    pub fn array(format: &str) -> Py<Self> {
        match format {
            "Zf" => Ok(Self {
                code: b'F',
                width: 8,
                big: false,
            }),
            "Zd" => Ok(Self {
                code: b'D',
                width: 16,
                big: false,
            }),
            "w" | "u" => Ok(Self {
                code: format.as_bytes()[0],
                width: 4,
                big: false,
            }),
            _ if format.len() == 1 && b"bBhHiIlLqQefd".contains(&format.as_bytes()[0]) => {
                Self::native(format)
            }
            _ => Err(value_error("bad typecode")),
        }
    }
    pub fn native(format: &str) -> Py<Self> {
        let f = format.strip_prefix('@').unwrap_or(format);
        if matches!(f, "Zf" | "Zd") {
            return Self::array(f);
        }
        if let [code] = f.as_bytes()
            && let Some(item) = Self::new(*code, true, false)
            && !b"xspFD".contains(code)
        {
            return Ok(item);
        }
        Err(value_error(
            "memoryview: destination format must be a native single character format",
        ))
    }
    pub fn alignment(self) -> usize {
        match self.code {
            b'F' => 4,
            b'D' => 8,
            _ => self.width,
        }
    }
    pub fn is_byte(self) -> bool {
        b"bBc".contains(&self.code)
    }
    fn little(self, bytes: &mut [u8]) {
        if self.big {
            if matches!(self.code, b'F' | b'D') {
                let (first, last) = bytes.split_at_mut(self.width / 2);
                first.reverse();
                last.reverse();
            } else {
                bytes.reverse()
            }
        }
    }
    pub fn read(self, bytes: &[u8]) -> Py {
        if bytes.len() != self.width {
            return Err(value_error("invalid buffer length"));
        }
        let mut buf = [0u8; 16];
        buf[..self.width].copy_from_slice(bytes);
        let b = &mut buf[..self.width];
        self.little(b);
        let single = |v: &[u8]| f32::from_le_bytes(v.try_into().unwrap()) as f64;
        let double = |v: &[u8]| f64::from_le_bytes(v.try_into().unwrap());
        Ok(match self.code {
            b'c' => V::bytes(vec![b[0]]),
            b'?' => V::bool(b[0] != 0),
            b'b' => V::int(b[0] as i8 as i64),
            b'B' => V::int(b[0] as i64),
            b'e' => V::float(half_to_float(u16::from_le_bytes([b[0], b[1]]))),
            b'f' => V::float(single(b)),
            b'd' => V::float(double(b)),
            b'F' => V::complex(single(&b[..4]), single(&b[4..])),
            b'D' => V::complex(double(&b[..8]), double(&b[8..])),
            b'u' | b'w' => {
                let point = u32::from_le_bytes(b.try_into().unwrap());
                V::str(
                    char::from_u32(point)
                        .ok_or_else(|| value_error("invalid Unicode code point"))?
                        .to_string(),
                )
            }
            c if c.is_ascii_lowercase() => V::big(BigInt::from_signed_bytes_le(b)),
            _ => V::big(BigInt::from_bytes_le(num_bigint::Sign::Plus, b)),
        })
    }
    pub fn encode(self, cx: &mut Vm, value: &V) -> Py<Vec<u8>> {
        let mut bytes = match self.code {
            b'c' => {
                let Some(Obj::Bytes(b)) = value.storage().obj() else {
                    return Err(ty("a bytes object of length 1 is required"));
                };
                if b.len() != 1 {
                    return Err(ty("a bytes object of length 1 is required"));
                }
                b.to_vec()
            }
            b'?' => vec![u8::from(cx.truth(value)?)],
            b'e' => float_to_half(cx.real(value)?)?.to_le_bytes().to_vec(),
            b'f' => single_bytes(cx.real(value)?)?.to_vec(),
            b'd' => cx.real(value)?.to_le_bytes().to_vec(),
            b'F' | b'D' => {
                let v = if let Some(Obj::Complex(a, b)) = value.storage().obj() {
                    (*a, *b)
                } else if let Some(f) = cx.special(value, "__complex__")? {
                    let res = cx.call0(&f)?;
                    let Some(Obj::Complex(a, b)) = res.storage().obj() else {
                        return Err(ty("__complex__ returned non-complex"));
                    };
                    (*a, *b)
                } else {
                    (cx.real(value)?, 0.0)
                };
                if self.code == b'F' {
                    [single_bytes(v.0)?, single_bytes(v.1)?].concat()
                } else {
                    [v.0.to_le_bytes(), v.1.to_le_bytes()].concat()
                }
            }
            b'w' | b'u' => {
                let mut s = value.as_str()?.chars();
                let code = s
                    .next()
                    .filter(|_| s.next().is_none())
                    .ok_or_else(|| ty("array item must be unicode character"))?;
                (code as u32).to_le_bytes().to_vec()
            }
            c => {
                let int = cx.index_integer(value)?;
                let mut encoded = if c.is_ascii_lowercase() || c == b'P' && int.is_negative() {
                    int.to_signed_bytes_le()
                } else {
                    if int.is_negative() {
                        return Err(value_error("negative value for unsigned format"));
                    }
                    int.to_bytes_le().1
                };
                if encoded.len() > self.width {
                    return Err(value_error("integer out of range for this format"));
                }
                encoded.resize(self.width, if int.is_negative() { 0xff } else { 0 });
                encoded
            }
        };
        self.little(&mut bytes);
        Ok(bytes)
    }
}
fn single_bytes(v: f64) -> Py<[u8; 4]> {
    let x = v as f32;
    if !x.is_finite() && v.is_finite() {
        return Err(overflow("float too large to pack with f format"));
    }
    Ok(x.to_le_bytes())
}
fn half_to_float(n: u16) -> f64 {
    let sign = if n & 0x8000 != 0 { -1.0 } else { 1.0 };
    let fraction = f64::from(n & 1023);
    let exponent = i32::from((n >> 10) & 31);
    sign * match exponent {
        0 => fraction * 2.0f64.powi(-24),
        31 if fraction == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (1024.0 + fraction) * 2.0f64.powi(exponent - 25),
    }
}
fn float_to_half(x: f64) -> Py<u16> {
    let sign = if x.is_sign_negative() { 0x8000 } else { 0 };
    let x = x.abs();
    let bits = if x.is_nan() {
        0x7e00
    } else if x.is_infinite() {
        0x7c00
    } else if x >= 65520.0 {
        return Err(overflow("float too large to pack with e format"));
    } else if x < 2.0f64.powi(-14) {
        (x * 2.0f64.powi(24)).round_ties_even() as u16
    } else {
        let exponent = ((x.to_bits() >> 52) & 2047) as i32 - 1023;
        let mantissa = (x * 2.0f64.powi(10 - exponent)).round_ties_even() as i32;
        (((exponent + 14) << 10) + mantissa) as u16
    };
    Ok(sign | bits)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_binary16_value_roundtrips_except_nan_payloads() {
        for bits in 0..=u16::MAX {
            let value = half_to_float(bits);
            if !value.is_nan() {
                assert_eq!(float_to_half(value).unwrap(), bits)
            }
        }
    }
}
