//! OpenSSL EVP contexts back _hashlib. The digest and HMAC operations
//! stay inside the statically linked library. Only explicit algorithms
//! whose provider initializes successfully are advertised.
use super::*;
use foreign_types::ForeignType;
use openssl::{
    error::ErrorStack,
    hash::MessageDigest,
    md::{Md, MdRef},
    md_ctx::MdCtx,
    pkey::PKey,
};
use openssl_sys as ffi;

const EXTRA: &str = "sha512_224 sha512_256 md5-sha1 ripemd160 sm3";

fn digest(name: &str) -> Option<&'static MdRef> {
    let alg = match name {
        "blake2b" => "blake2b512".to_owned(),
        "blake2s" => "blake2s256".to_owned(),
        "shake_128" => "shake128".to_owned(),
        "shake_256" => "shake256".to_owned(),
        _ => name.replace('_', "-"),
    };
    let md = MessageDigest::from_name(&alg)?;
    Md::from_nid(md.type_())
}

fn names() -> impl Iterator<Item = &'static str> {
    ALGORITHMS
        .split_ascii_whitespace()
        .chain(EXTRA.split_ascii_whitespace())
}

pub(super) fn algorithms() -> V {
    let available = names()
        .filter(|name| {
            let Some(md) = digest(name) else { return false };
            MdCtx::new().and_then(|mut cx| cx.digest_init(md)).is_ok()
        })
        .map(V::str)
        .collect();
    V::tuple(available)
}

fn algorithm(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    match name.as_str() {
        "blake2b512" | "blake2b-512" => Some("blake2b"),
        "blake2s256" | "blake2s-256" => Some("blake2s"),
        _ => names().find(|&key| {
            key == name
                || key.replace('_', "-") == name
                || key
                    .strip_prefix("shake_")
                    .is_some_and(|bits| name == format!("shake{bits}"))
                || key
                    .strip_prefix("sha")
                    .is_some_and(|bits| name == format!("sha-{bits}"))
        }),
    }
}

fn failed(_: ErrorStack) -> V {
    value_error("OpenSSL digest operation failed")
}

pub(super) struct Context {
    ctx: MdCtx,
    pub(super) size: usize,
    mac: bool,
}

impl Context {
    pub(super) fn copied(&self) -> Py<Self> {
        let copy = MdCtx::new().map_err(failed)?;
        // SAFETY: the two initialized contexts are distinct and live for
        // the call. OpenSSL copies the provider state, including HMAC keys.
        if unsafe { ffi::EVP_MD_CTX_copy_ex(copy.as_ptr(), self.ctx.as_ptr()) } != 1 {
            return Err(failed(ErrorStack::get()));
        }
        Ok(Self {
            ctx: copy,
            size: self.size,
            mac: self.mac,
        })
    }
    pub(super) fn update(&mut self, bytes: &[u8]) -> Py<()> {
        if self.mac {
            self.ctx.digest_sign_update(bytes)
        } else {
            self.ctx.digest_update(bytes)
        }
        .map_err(failed)
    }
    pub(super) fn finish(mut self, out: &mut [u8]) -> Py<()> {
        let actual = if self.mac {
            self.ctx.digest_sign_final(Some(out)).map_err(failed)?
        } else if self.size == 0 {
            return self.ctx.digest_final_xof(out).map_err(failed);
        } else {
            self.ctx.digest_final(out).map_err(failed)?
        };
        if actual != out.len() {
            return Err(value_error("unexpected OpenSSL output length"));
        }
        Ok(())
    }
}

pub(in crate::stdlib) fn call(vm: &mut Vm, op: &str, args: &[V], kw: &Kw) -> Py {
    if op == "get_fips_mode" {
        arity(op, args, 0, 0)?;
        no_kw(op, kw)?;
        // SAFETY: NULL selects the default library context.
        return Ok(V::int(
            unsafe { ffi::EVP_default_properties_is_fips_enabled(std::ptr::null_mut()) }.into(),
        ));
    }
    let mac = op == "_hmac_new";
    let (name, data, key) = if mac {
        arity(op, args, 3, 3)?;
        no_kw(op, kw)?;
        let key = kdf_input(&args[1])?;
        (
            args[0].as_str()?,
            (!args[2].is_none()).then_some(&args[2]),
            Some(key),
        )
    } else {
        arity(op, args, 1, 2)?;
        let name = args[0].as_str()?;
        (name, bind_data(vm, name, &args[1..], kw, false)?, None)
    };
    if name.contains('\0') {
        return Err(value_error("embedded null character"));
    }
    let Some(name) = algorithm(name) else {
        return ok();
    };
    let xof = name.starts_with("shake_");
    if mac && xof {
        return ok();
    }
    let Some(md) = digest(name) else { return ok() };
    let mut ctx = MdCtx::new().map_err(failed)?;
    if let Some(key) = key {
        if key.len() > i32::MAX as usize {
            return Err(overflow("key too long"));
        }
        // The legacy EVP_PKEY_new_mac_key API rejects a zero-byte
        // secret. The raw key API preserves that valid input verbatim.
        let pkey =
            PKey::private_key_from_raw_bytes(&key, openssl::pkey::Id::HMAC).map_err(failed)?;
        if ctx.digest_sign_init(Some(md), &pkey).is_err() {
            return ok();
        }
    } else if ctx.digest_init(md).is_err() {
        return ok();
    }
    let size = if xof { 0 } else { md.size() };
    let engine = Engine::OpenSsl(Context { ctx, size, mac });
    let mut state = State {
        name,
        block: md.block_size() as i64,
        engine,
    };
    if let Some(value) = data {
        state.update(value)?;
    }
    Ok(state.value())
}
