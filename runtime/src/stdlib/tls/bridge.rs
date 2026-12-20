//! Narrow bindings for OpenSSL queries not exposed by rust-openssl.
use super::*;
use foreign_types::{ForeignType, ForeignTypeRef};
use openssl::{
    nid::Nid,
    ssl::{Ssl, SslCipherRef, SslVerifyMode},
};
use openssl_sys as ffi;

unsafe extern "C" {
    fn SSL_set_post_handshake_auth(ssl: *mut ffi::SSL, enabled: i32);
    fn SSL_verify_client_post_handshake(ssl: *mut ffi::SSL) -> i32;
    fn SSL_get_ciphers(ssl: *const ffi::SSL) -> *const ffi::OPENSSL_STACK;
    fn SSL_CIPHER_get_id(c: *const ffi::SSL_CIPHER) -> u32;
    fn SSL_CIPHER_is_aead(c: *const ffi::SSL_CIPHER) -> i32;
    fn SSL_CIPHER_get_kx_nid(c: *const ffi::SSL_CIPHER) -> i32;
    fn SSL_CIPHER_get_auth_nid(c: *const ffi::SSL_CIPHER) -> i32;
    fn X509_check_ca(cert: *mut ffi::X509) -> i32;
    fn SSL_get1_builtin_sigalgs(libctx: *mut ffi::OSSL_LIB_CTX) -> *mut std::ffi::c_char;
}

pub(super) fn enable_pha(ssl: &mut Ssl, server: bool) {
    // POST_HANDSHAKE only applies to servers already verifying peers.
    // Clients advertise the extension without changing verification mode.
    if server {
        let mode = ssl.verify_mode();
        if mode.contains(SslVerifyMode::PEER) {
            const VERIFY_POST_HANDSHAKE: i32 = 0x08;
            ssl.set_verify_callback(
                mode | SslVerifyMode::from_bits_retain(VERIFY_POST_HANDSHAKE),
                distrust::verify,
            );
        }
    } else {
        // SAFETY: exclusive access to the newly allocated SSL.
        unsafe { SSL_set_post_handshake_auth(ssl.as_ptr(), 1) }
    }
}

pub(super) fn request_auth(stream: &mut SslStream<Transport>) -> Py {
    // SAFETY: the stream is exclusively held for the call. OpenSSL queues the
    // request and transmits it on a subsequent handshake or write.
    if unsafe { SSL_verify_client_post_handshake(stream.ssl().as_ptr()) } == 1 {
        ok()
    } else {
        Err(ssl_error(ErrorStack::get()))
    }
}

pub(super) fn is_ca(value: &V) -> Py {
    let cert = X509::from_der(&bytes_data(value)?).map_err(ssl_error)?;
    // SAFETY: cert owns the decoded X509 for the full call.
    Ok(V::bool(unsafe { X509_check_ca(cert.as_ptr()) } > 0))
}

fn long_name(id: i32) -> V {
    if id == 0 {
        return V::NONE;
    }
    Nid::from_raw(id).long_name().map_or(V::NONE, V::str)
}

pub(super) fn ciphers(ctx: &V) -> Py {
    let Resource::Context(ctx) = resource(ctx)? else {
        return Err(ty("expected SSLContext"));
    };
    let ssl = Ssl::new(ctx).map_err(ssl_error)?;
    let mut out = Vec::new();
    // SAFETY: SSL owns the borrowed stack and keeps its SSL_CIPHER entries
    // alive throughout the read. Nothing mutates SSL or retains these pointers.
    unsafe {
        let entries = SSL_get_ciphers(ssl.as_ptr());
        if entries.is_null() {
            return Ok(V::list(out));
        }
        for i in 0..ffi::OPENSSL_sk_num(entries) {
            let p = ffi::OPENSSL_sk_value(entries, i).cast::<ffi::SSL_CIPHER>();
            if p.is_null() {
                continue;
            }
            let c = SslCipherRef::from_ptr(p);
            let bits = c.bits();
            let item = V::dict();
            item.put("id", V::int(SSL_CIPHER_get_id(p).into()));
            item.put("name", V::str(c.name()));
            item.put("protocol", V::str(c.version()));
            item.put("description", V::str(c.description().trim_end()));
            item.put("strength_bits", V::int(bits.secret.into()));
            item.put("alg_bits", V::int(bits.algorithm.into()));
            item.put("aead", V::bool(SSL_CIPHER_is_aead(p) != 0));
            item.put("symmetric", long_name(ffi::SSL_CIPHER_get_cipher_nid(p)));
            item.put("digest", long_name(ffi::SSL_CIPHER_get_digest_nid(p)));
            item.put("kea", long_name(SSL_CIPHER_get_kx_nid(p)));
            item.put("auth", long_name(SSL_CIPHER_get_auth_nid(p)));
            out.push(item);
        }
    }
    Ok(V::list(out))
}

// These SSL_CTX_ctrl selectors are macros in the vendored OpenSSL headers.
const SSL_CTRL_SET_CLIENT_SIGALGS_LIST: i32 = 102;
const SSL_CTRL_GET0_IMPLEMENTED_GROUPS: i32 = 139;

pub(super) fn client_sigalgs(ctx: &mut openssl::ssl::SslContextBuilder, names: &str) -> Py<()> {
    let list = std::ffi::CString::new(names).map_err(|_| value_error("embedded null character"))?;
    // SAFETY: OpenSSL parses this read-only string during the call. Only
    // this builder owns the context and no pointer into the input is kept.
    let rc = unsafe {
        ffi::SSL_CTX_ctrl(
            ctx.as_ptr(),
            SSL_CTRL_SET_CLIENT_SIGALGS_LIST,
            0,
            list.as_ptr().cast_mut().cast(),
        )
    };
    if rc != 1 {
        let _ = ErrorStack::get();
        return Err(fail("unrecognized signature algorithm"));
    }
    Ok(())
}

pub(super) fn groups(ctx: &V, aliases: bool) -> Py {
    let Resource::Context(ctx) = resource(ctx)? else {
        return Err(ty("expected SSLContext"));
    };
    // SAFETY: the caller owns only the temporary OPENSSL_STACK. The const
    // strings are held by OpenSSL and copied while the context is alive.
    unsafe {
        let names = ffi::OPENSSL_sk_new_null();
        if names.is_null() {
            return Err(err("MemoryError", ""));
        }
        let rc = ffi::SSL_CTX_ctrl(
            ctx.as_ptr(),
            SSL_CTRL_GET0_IMPLEMENTED_GROUPS,
            aliases.into(),
            names.cast(),
        );
        let mut out = Vec::new();
        if rc == 1 {
            for i in 0..ffi::OPENSSL_sk_num(names) {
                let p = ffi::OPENSSL_sk_value(names, i);
                if !p.is_null() {
                    out.push(V::str(std::ffi::CStr::from_ptr(p.cast()).to_string_lossy()));
                }
            }
        }
        ffi::OPENSSL_sk_free(names);
        if rc != 1 {
            return Err(ssl_error(ErrorStack::get()));
        }
        Ok(V::list(out))
    }
}

pub(super) fn selected_group(ssl: &openssl::ssl::SslRef) -> V {
    if ssl.session().is_none() {
        return V::NONE;
    }
    // SAFETY: SSL_get0_group_name requires a live session. Its result is
    // borrowed from the connection and is copied before returning.
    unsafe {
        let name = ffi::SSL_get0_group_name(ssl.as_ptr());
        if name.is_null() {
            V::NONE
        } else {
            V::str(std::ffi::CStr::from_ptr(name).to_string_lossy())
        }
    }
}

pub(super) fn sigalgs() -> Py {
    // SAFETY: null selects the default OpenSSL library context. get1 gives
    // ownership to the caller, and the copy outlives the native allocation.
    let names = unsafe {
        let ptr = SSL_get1_builtin_sigalgs(std::ptr::null_mut());
        if ptr.is_null() {
            return Err(err("MemoryError", ""));
        }
        let text = std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned();
        ffi::OPENSSL_free(ptr.cast());
        text
    };
    Ok(V::list(names.split(':').map(V::str).collect()))
}
