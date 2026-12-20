//! RustCrypto and blake2_simd supply incremental digest state. The KDF bindings use the
//! same statically linked OpenSSL library as TLS.
use super::*;
use sha2::digest::{DynDigest, ExtendableOutput, Update};
mod blake;
pub(super) mod provider;
use methods::binary::bytes_data;
use subtle::ConstantTimeEq;

const ALGORITHMS: &str = "md5 sha1 sha224 sha256 sha384 sha512 sha3_224 sha3_256 sha3_384 sha3_512 shake_128 shake_256 blake2b blake2s";
pub fn init(cx: &mut Vm, attrs: &V) -> Py<()> {
    export(attrs, "_native_hashlib", "_evp_new _hmac_new get_fips_mode");
    attrs.put("openssl_md_meth_names", provider::algorithms());
    export(attrs, "hashlib", ALGORITHMS);
    export(attrs, "hashlib", "pbkdf2_hmac scrypt");
    for name in ["algorithms_guaranteed", "algorithms_available"] {
        let set = V::set(false);
        for alg in ALGORITHMS.split_whitespace() {
            cx.put_item(&set, &V::str(alg), &V::NONE)?;
        }
        attrs.put(name, set);
    }
    Ok(())
}

enum Engine {
    OpenSsl(provider::Context),
    Fixed(Box<dyn DynDigest>),
    Shake128(sha3::Shake128),
    Shake256(sha3::Shake256),
    Blake2b(Box<blake2b_simd::State>, usize),
    Blake2s(Box<blake2s_simd::State>, usize),
}
pub struct State {
    name: &'static str,
    block: i64,
    engine: Engine,
}
impl State {
    fn copied(&self) -> Py<Self> {
        let engine = match &self.engine {
            Engine::Fixed(h) => Engine::Fixed(h.clone()),
            Engine::Shake128(h) => Engine::Shake128(h.clone()),
            Engine::Shake256(h) => Engine::Shake256(h.clone()),
            Engine::Blake2b(h, len) => Engine::Blake2b(h.clone(), *len),
            Engine::Blake2s(h, len) => Engine::Blake2s(h.clone(), *len),
            Engine::OpenSsl(h) => Engine::OpenSsl(h.copied()?),
        };
        Ok(Self {
            name: self.name,
            block: self.block,
            engine,
        })
    }
    pub fn params(&self) -> (&'static str, i64, i64) {
        let size = match &self.engine {
            Engine::OpenSsl(h) => h.size,
            Engine::Fixed(h) => h.output_size(),
            Engine::Blake2b(_, size) | Engine::Blake2s(_, size) => *size,
            _ => 0,
        };
        (self.name, size as i64, self.block)
    }
    fn update(&mut self, v: &V) -> Py {
        let buffer;
        let other;
        let bytes = match v.storage().obj() {
            Some(Obj::Bytes(b)) => &b[..],
            Some(Obj::ByteArray(b)) => {
                buffer = b.borrow();
                &buffer[..]
            }
            Some(Obj::Memory(m)) if !m.contiguous() => {
                return Err(err("BufferError", "underlying buffer is not C-contiguous"));
            }
            _ => {
                other = bytes_data(v)?;
                &other[..]
            }
        };
        match &mut self.engine {
            Engine::OpenSsl(h) => h.update(bytes)?,
            Engine::Fixed(h) => h.update(bytes),
            Engine::Shake128(h) => h.update(bytes),
            Engine::Shake256(h) => h.update(bytes),
            Engine::Blake2b(h, _) => {
                h.update(bytes);
            }
            Engine::Blake2s(h, _) => {
                h.update(bytes);
            }
        }
        ok()
    }
    fn finish(self, size: usize) -> Py<Vec<u8>> {
        let mut out = vec![];
        out.py_reserve_exact(size)?;
        out.resize(size, 0);
        match self.engine {
            Engine::OpenSsl(h) => h.finish(&mut out)?,
            Engine::Fixed(h) => return Ok(h.finalize().into_vec()),
            Engine::Shake128(h) => h.finalize_xof_into(&mut out),
            Engine::Shake256(h) => h.finalize_xof_into(&mut out),
            Engine::Blake2b(h, _) => out.copy_from_slice(h.finalize().as_bytes()),
            Engine::Blake2s(h, _) => out.copy_from_slice(h.finalize().as_bytes()),
        }
        Ok(out)
    }
    fn value(self) -> V {
        V::new(Obj::Hash(Box::new(RefCell::new(self))))
    }
}
fn bind_data<'a>(
    vm: &mut Vm,
    n: &str,
    args: &'a [V],
    kw: &'a Kw,
    blake: bool,
) -> Py<Option<&'a V>> {
    arity(n, args, 0, 1)?;
    if !args.is_empty() && kw.contains_key("data") {
        return Err(ty(format!(
            "argument for {n}() given by name ('data') and position (1)"
        )));
    }
    if blake {
        keywords(
            n,
            kw,
            &[
                "data",
                "string",
                "digest_size",
                "usedforsecurity",
                "key",
                "salt",
                "person",
                "fanout",
                "depth",
                "leaf_size",
                "node_offset",
                "node_depth",
                "inner_size",
                "last_node",
            ],
        )?;
    } else {
        keywords(n, kw, &["data", "string", "usedforsecurity"])?
    }
    if let Some(flag) = kw.get("usedforsecurity") {
        vm.truth(flag)?;
    }
    let mut data = args.first().or_else(|| kw.get("data"));
    if let Some(old) = kw.get("string") {
        if data.is_some() {
            return Err(ty(
                "'data' and 'string' are mutually exclusive and support for 'string' keyword parameter is slated for removal in a future version.",
            ));
        }
        vm.warn("DeprecationWarning","the 'string' keyword parameter is deprecated since Python 3.15 and slated for removal in Python 3.19; use the 'data' keyword parameter or pass the data to hash as a positional argument instead",1)?;
        data = Some(old);
    }
    Ok(data)
}

pub fn new(vm: &mut Vm, n: &str, args: &[V], kw: &Kw) -> Py {
    let name = ALGORITHMS
        .split_whitespace()
        .find(|a| *a == n)
        .ok_or_else(|| value_error(format!("unsupported hash algorithm {n}")))?;
    let data = bind_data(vm, n, args, kw, matches!(name, "blake2b" | "blake2s"))?;
    macro_rules! fixed {
        ($ty:ty,$block:expr) => {
            (Engine::Fixed(Box::new(<$ty>::default())), $block)
        };
    }
    let (engine, block) = match name {
        "md5" => fixed!(md5::Md5, 64),
        "sha1" => fixed!(sha1::Sha1, 64),
        "sha224" => fixed!(sha2::Sha224, 64),
        "sha256" => fixed!(sha2::Sha256, 64),
        "sha384" => fixed!(sha2::Sha384, 128),
        "sha512" => fixed!(sha2::Sha512, 128),
        "sha3_224" => fixed!(sha3::Sha3_224, 144),
        "sha3_256" => fixed!(sha3::Sha3_256, 136),
        "sha3_384" => fixed!(sha3::Sha3_384, 104),
        "sha3_512" => fixed!(sha3::Sha3_512, 72),
        "shake_128" => (Engine::Shake128(sha3::Shake128::default()), 168),
        "shake_256" => (Engine::Shake256(sha3::Shake256::default()), 136),
        "blake2b" | "blake2s" => blake::engine(vm, name, kw)?,
        _ => return Err(value_error(format!("unsupported hash type {name}"))),
    };
    let mut state = State {
        name,
        block,
        engine,
    };
    if let Some(data) = data {
        state.update(data)?;
    }
    Ok(state.value())
}
pub fn method(h: &RefCell<State>, n: &str, args: &[V], kw: &Kw) -> Py {
    no_kw(n, kw)?;
    if n == "update" {
        arity(n, args, 1, 1)?;
        return h.borrow_mut().update(&args[0]);
    }
    let state = h.borrow().copied()?;
    if n == "copy" {
        arity(n, args, 0, 0)?;
        return Ok(state.value());
    }
    let size = state.params().1;
    let size = if size == 0 {
        arity(n, args, 1, 1)?;
        usize::try_from(args[0].as_i64()?)
            .map_err(|_| value_error("length must be non-negative"))?
    } else {
        arity(n, args, 0, 0)?;
        size as usize
    };
    if size >= (1 << 29) {
        return Err(value_error("length is too large"));
    }
    let bytes = state.finish(size)?;
    if n == "digest" {
        Ok(V::bytes(bytes))
    } else {
        Ok(V::str(
            bytes.iter().map(|v| format!("{v:02x}")).collect::<String>(),
        ))
    }
}
pub fn compare(args: &[V], kw: &Kw) -> Py {
    arity("compare_digest", args, 2, 2)?;
    no_kw("compare_digest", kw)?;
    if let (Some(a), Some(b)) = (args[0].text(), args[1].text()) {
        if !a.is_ascii() || !b.is_ascii() {
            return Err(ty(
                "comparing strings with non-ASCII characters is not supported",
            ));
        }
        return Ok(V::bool(bool::from(a.as_bytes().ct_eq(b.as_bytes()))));
    }
    Ok(V::bool(bool::from(
        bytes_data(&args[0])?.ct_eq(&bytes_data(&args[1])?),
    )))
}

// The Python wrappers bind positional-only and keyword-only parameters.
// Check every value before entering a library that accepts C-sized integers.
fn kdf_input(value: &V) -> Py<Vec<u8>> {
    if let Some(Obj::Memory(m)) = value.storage().obj()
        && !m.contiguous()
    {
        return Err(err("BufferError", "underlying buffer is not C-contiguous"));
    }
    let data = bytes_data(value)?;
    if data.len() > i32::MAX as usize {
        return Err(overflow("input is too long"));
    }
    Ok(data)
}
fn output(length: i64) -> Py<Vec<u8>> {
    if length <= 0 {
        return Err(value_error("key length must be greater than 0"));
    }
    if length > i64::from(i32::MAX) {
        return Err(overflow("key length is too great"));
    }
    let mut data = Vec::new();
    data.py_reserve_exact(length as usize)?;
    data.resize(length as usize, 0);
    Ok(data)
}
pub fn derive(vm: &mut Vm, n: &str, args: &[V], kw: &Kw) -> Py {
    use openssl::{hash::MessageDigest, pkcs5};
    no_kw(n, kw)?;
    if n == "pbkdf2_hmac" {
        arity(n, args, 5, 5)?;
        let name = args[0].as_str()?;
        if name.contains('\0') {
            return Err(value_error("embedded null character"));
        }
        let normalized = name.to_ascii_lowercase().replace('_', "-");
        let canonical = match normalized.as_str() {
            "blake2b" => "blake2b512",
            "blake2s" => "blake2s256",
            other => other,
        };
        // The Python wrapper provides a distinct ValueError subclass for
        // unknown algorithm names. A successful derivation always yields bytes.
        let Some(md) = MessageDigest::from_name(canonical) else {
            return ok();
        };
        let password = kdf_input(&args[1])?;
        let salt = kdf_input(&args[2])?;
        let rounds = vm.index(&args[3])?;
        if rounds < 1 {
            return Err(value_error("iteration value must be greater than 0"));
        }
        if rounds > i64::from(i32::MAX) {
            return Err(overflow("iteration value is too great"));
        }
        let len = if args[4].is_none() {
            md.size() as i64
        } else {
            vm.index(&args[4])?
        };
        let mut key = output(len)?;
        pkcs5::pbkdf2_hmac(&password, &salt, rounds as usize, md, &mut key)
            .map_err(|_| value_error("unsupported hash type or invalid parameters"))?;
        Ok(V::bytes(key))
    } else {
        arity(n, args, 7, 7)?;
        let password = kdf_input(&args[0])?;
        let salt = kdf_input(&args[1])?;
        let positive = |v: &V| {
            u64::try_from(v.as_i64()?).map_err(|_| value_error("parameter must be non-negative"))
        };
        let n = positive(&args[2])?;
        if n < 2 || !n.is_power_of_two() {
            return Err(value_error("n must be a power of 2"));
        }
        let r = positive(&args[3])?;
        let p = positive(&args[4])?;
        let maxmem = positive(&args[5])?;
        if maxmem > i32::MAX as u64 {
            return Err(value_error(
                "maxmem must be positive and smaller than 2147483648",
            ));
        }
        let mut key = output(vm.index(&args[6])?)?;
        pkcs5::scrypt(&password, &salt, n, r, p, maxmem, &mut key)
            .map_err(|_| value_error("invalid parameter combination for n, r, p, and maxmem"))?;
        Ok(V::bytes(key))
    }
}
