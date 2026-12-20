use super::*;
mod quoted;
mod radix;

const B32: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const B85: &[u8] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!#$%&()*+-;<=>?@^_`{|}~";
const A85: &[u8] =
    b"!\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstu";
const UU: &[u8] = b" !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_";
pub fn init(vm: &Vm, ns: &V) {
    export(
        ns,
        "binascii",
        "a2b_ascii85 a2b_base32 a2b_base64 a2b_base85 a2b_hex a2b_qp a2b_uu b2a_ascii85 b2a_base32 b2a_base64 b2a_base85 b2a_hex b2a_qp b2a_uu crc32 crc_hqx hexlify unhexlify",
    );
    for name in ["Error", "Incomplete"] {
        ns.put(name, vm.classes[name].clone())
    }
    for (name,chars) in [
        ("BASE32",B32),("BASE64",B64),("ASCII85",A85),("BASE85",B85),("UU",UU),
        ("BASE32HEX",b"0123456789ABCDEFGHIJKLMNOPQRSTUV"),
        ("BINHEX",b"!\"#$%&'()*+,-012345689@ABCDEFGHIJKLMNPQRSTUVXYZ[`abcdefhijklmpqr"),
        ("CRYPT",b"./0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"),
        ("URLSAFE_BASE64",b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"),
        ("Z85",b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.-:+=^!/*?&<>()[]{}@%$#"),
    ]{ns.put(&format!("{name}_ALPHABET"),V::bytes(chars.to_vec()));}
}
fn bad(s: &str) -> V {
    err("Error", s)
}
impl Vm {
    fn binary_input(&mut self, x: &V) -> Py<Vec<u8>> {
        self.with_buffer(x, false, |_, m| m.read_contiguous(|data| Ok(data.to_vec())))
    }
    fn ascii_input(&mut self, x: &V) -> Py<Vec<u8>> {
        if let Some(s) = x.text() {
            if !s.is_ascii() {
                return Err(value_error(
                    "string argument should contain only ASCII characters",
                ));
            }
            Ok(s.as_bytes().to_vec())
        } else {
            self.binary_input(x)
        }
    }
}
fn hqx(bytes: &[u8], mut crc: u16) -> u16 {
    for &b in bytes {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}
fn unhex(bytes: &[u8], ignore: &[u8]) -> Py<Vec<u8>> {
    let mut nibble = None;
    let mut result = Vec::with_capacity(bytes.len() / 2);
    for &byte in bytes {
        if let Some(d) = char::from(byte).to_digit(16) {
            if let Some(h) = nibble.take() {
                result.push((h << 4) | d as u8)
            } else {
                nibble = Some(d as u8)
            }
        } else if !ignore.contains(&byte) {
            return Err(bad("Non-hexadecimal digit found"));
        }
    }
    if nibble.is_some() {
        return Err(bad("Odd-length string"));
    }
    Ok(result)
}
fn uu_encode(bytes: &[u8], backtick: bool) -> Py<Vec<u8>> {
    if bytes.len() > 45 {
        return Err(bad("At most 45 bytes at once"));
    }
    let mut out = vec![bytes.len() as u8 + 32];
    let mut rest = radix::encode(bytes, UU, false, 0, false)?;
    rest.resize(rest.len().next_multiple_of(4), b' ');
    out.append(&mut rest);
    if backtick {
        for c in &mut out {
            if *c == b' ' {
                *c = b'`'
            }
        }
    }
    out.push(b'\n');
    Ok(out)
}
fn uu_decode(bytes: &[u8]) -> Py<Vec<u8>> {
    let Some((&first, rest)) = bytes.split_first() else {
        return Err(bad("Empty input"));
    };
    let size = (first.wrapping_sub(32) & 63) as usize;
    let count = (size * 8).div_ceil(6);
    let mut chars = Vec::with_capacity(count);
    for &byte in rest {
        if chars.len() >= count {
            if !matches!(byte, b' ' | b'`' | b'\n' | b'\r') {
                return Err(bad("Trailing garbage"));
            }
        } else if matches!(byte, b'\r' | b'\n' | b'`') {
            chars.push(b' ')
        } else if (32..=95).contains(&byte) {
            chars.push(byte)
        } else {
            return Err(bad("Illegal char"));
        }
    }
    chars.resize(count, b' ');
    radix::decode(&chars, UU, false, true, &[], false)
}
impl Vm {
    fn ascii_flag(&mut self, flag: Option<&V>, default: bool) -> Py<bool> {
        if let Some(v) = flag {
            self.truth(v)
        } else {
            Ok(default)
        }
    }
    pub fn ascii_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        match n {
            "crc32" | "crc_hqx" => {
                no_kw(n, kw)?;
                arity(n, args, if n == "crc32" { 1 } else { 2 }, 2)?;
                let bytes = self.binary_input(&args[0])?;
                let crc = if let Some(v) = args.get(1) {
                    (self.index_integer(v)? & BigInt::from(u32::MAX))
                        .to_u32()
                        .unwrap()
                } else {
                    0
                };
                if n == "crc_hqx" {
                    return Ok(V::int(i64::from(hqx(&bytes, crc as u16))));
                }
                return Ok(V::int(i64::from(zlib_rs::crc32::crc32(crc, &bytes))));
            }
            "hexlify" | "b2a_hex" => {
                let [data, sep, step] = named(n, args, kw, ["data", "sep", "bytes_per_sep"], 1)?;
                let mut opts = Kw::new();
                if let Some(v) = sep {
                    opts.insert("sep".into(), v.clone());
                }
                if let Some(v) = step {
                    opts.insert("bytes_per_sep".into(), v.clone());
                }
                let source = self.binary_input(data.unwrap())?;
                let hex = self.hex_buffer(&source, &[], &opts)?;
                return Ok(V::bytes(hex.text().unwrap().as_bytes().to_vec()));
            }
            "a2b_qp" => {
                let [data, header] = named(n, args, kw, ["data", "header"], 1)?;
                return Ok(V::bytes(quoted::decode(
                    &self.ascii_input(data.unwrap())?,
                    self.ascii_flag(header, false)?,
                )));
            }
            "b2a_qp" => {
                let [data, qt, text, header] =
                    named(n, args, kw, ["data", "quotetabs", "istext", "header"], 1)?;
                return Ok(V::bytes(quoted::encode(
                    &self.binary_input(data.unwrap())?,
                    self.ascii_flag(qt, false)?,
                    self.ascii_flag(text, true)?,
                    self.ascii_flag(header, false)?,
                )));
            }
            _ => {}
        }
        arity(n, args, 1, 1)?;
        let allowed: &[&str] = match n {
            "a2b_uu" => &[],
            "b2a_uu" => &["backtick"],
            "unhexlify" | "a2b_hex" => &["ignorechars"],
            "b2a_base64" => &["alphabet", "padded", "wrapcol", "newline"],
            "b2a_base32" => &["alphabet", "padded", "wrapcol"],
            "a2b_base64" => &[
                "alphabet",
                "strict_mode",
                "ignorechars",
                "padded",
                "canonical",
            ],
            "a2b_base32" => &["alphabet", "ignorechars", "padded", "canonical"],
            "b2a_base85" => &["alphabet", "wrapcol", "pad"],
            "b2a_ascii85" => &["adobe", "wrapcol", "foldspaces", "pad"],
            "a2b_base85" => &["alphabet", "ignorechars", "canonical"],
            "a2b_ascii85" => &["adobe", "ignorechars", "foldspaces", "canonical"],
            _ => return Err(unsupported(n)),
        };
        keywords(n, kw, allowed)?;
        let encode = n.starts_with("b2a_");
        let bytes = if encode {
            self.binary_input(&args[0])?
        } else {
            self.ascii_input(&args[0])?
        };
        let ignore = kw
            .get("ignorechars")
            .map(|x| self.binary_input(x))
            .transpose()?
            .unwrap_or_default();
        if n == "unhexlify" || n == "a2b_hex" {
            return unhex(&bytes, &ignore).map(V::bytes);
        }
        if n == "a2b_uu" {
            return uu_decode(&bytes).map(V::bytes);
        }
        if n == "b2a_uu" {
            return uu_encode(&bytes, self.ascii_flag(kw.get("backtick"), false)?).map(V::bytes);
        }
        let width = kw
            .get("wrapcol")
            .map(|v| self.index(v))
            .transpose()?
            .unwrap_or(0);
        let width =
            usize::try_from(width).map_err(|_| value_error("Cannot convert negative int"))?;
        let original = match &n[4..] {
            "base32" => B32,
            "base64" => B64,
            "ascii85" => A85,
            _ => B85,
        };
        let alphabet = kw
            .get("alphabet")
            .map(|x| {
                if !encode && !matches!(x.storage().obj(), Some(Obj::Bytes(_))) {
                    return Err(ty("alphabet must be bytes"));
                }
                self.binary_input(x)
            })
            .transpose()?;
        let alphabet = alphabet.as_deref().unwrap_or(original);
        if alphabet.len() != original.len() {
            return Err(value_error(format!(
                "alphabet must be {} characters long",
                original.len()
            )));
        }
        let canonical = self.ascii_flag(kw.get("canonical"), false)?;
        let data = if original.len() == 85 {
            let ascii = original == A85;
            let fold = self.ascii_flag(kw.get("foldspaces"), false)?;
            let adobe = self.ascii_flag(kw.get("adobe"), false)?;
            if encode {
                let pad = self.ascii_flag(kw.get("pad"), false)?;
                radix::encode85(&bytes, alphabet, ascii, fold, pad, adobe, width)?
            } else {
                radix::decode85(&bytes, alphabet, ascii, fold, adobe, &ignore, canonical)?
            }
        } else {
            let padded = self.ascii_flag(kw.get("padded"), true)?;
            if encode {
                let newline = self.ascii_flag(kw.get("newline"), original == B64)?;
                radix::encode(&bytes, alphabet, padded, width, newline)?
            } else {
                let strict = self.ascii_flag(
                    kw.get("strict_mode"),
                    original == B32 || kw.contains_key("ignorechars"),
                )?;
                radix::decode(&bytes, alphabet, padded, strict, &ignore, canonical)?
            }
        };
        Ok(V::bytes(data))
    }
}
