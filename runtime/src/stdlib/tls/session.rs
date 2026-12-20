//! Session secrets stay inside OpenSSL. Retain the originating context so
//! address reuse cannot cause an unrelated context to pass the identity check.
use super::*;
use foreign_types::ForeignTypeRef;
use openssl::ssl::SslRef;
use openssl_sys as ffi;

unsafe extern "C" {
    fn SSL_SESSION_has_ticket(session: *const ffi::SSL_SESSION) -> i32;
    fn SSL_SESSION_get_ticket_lifetime_hint(session: *const ffi::SSL_SESSION) -> libc::c_ulong;
}
pub(super) fn get(ssl: &SslRef) -> V {
    let Some(session) = ssl.session() else {
        return V::NONE;
    };
    let handle = native(Resource::Session(
        session.to_owned(),
        ssl.ssl_context().to_owned(),
    ));
    // SAFETY: SSL holds a strong reference to the session across both queries.
    let (ticket, lifetime) = unsafe {
        (
            SSL_SESSION_has_ticket(session.as_ptr()) != 0,
            SSL_SESSION_get_ticket_lifetime_hint(session.as_ptr()),
        )
    };
    V::tuple(vec![
        handle,
        V::bytes(session.id().to_vec()),
        V::int(session.time()),
        V::int(session.timeout()),
        V::bool(ticket),
        V::int(lifetime as i64),
    ])
}

pub(super) fn set(stream: &mut SslStream<Transport>, handle: &V) -> Py {
    let Resource::Session(session, original) = resource(handle)? else {
        return Err(ty("Value is not a SSLSession."));
    };
    let ssl = stream.ssl();
    if !std::ptr::eq(ssl.ssl_context(), original.as_ref()) {
        return Err(value_error("Session refers to a different SSLContext."));
    }
    if ssl.is_server() {
        return Err(value_error("Cannot set session for server-side SSLSocket."));
    }
    if ssl.is_init_finished() {
        return Err(value_error("Cannot set session after handshake."));
    }
    // SAFETY: exclusive stream access, same SSL_CTX verified above. OpenSSL
    // takes its own counted reference on success.
    if unsafe { ffi::SSL_set_session(ssl.as_ptr(), session.as_ref().as_ptr()) } != 1 {
        return Err(ssl_error(ErrorStack::get()));
    }
    ok()
}

pub(super) fn stats(value: &V) -> Py {
    let Resource::Context(ctx) = resource(value)? else {
        return Err(ty("expected SSLContext"));
    };
    let stats = V::dict();
    // SSL_CTX_sess_* statistics are SSL_CTX_ctrl macros in openssl/ssl.h.
    for (name, cmd) in [
        ("number", 20),
        ("connect", 21),
        ("connect_good", 22),
        ("connect_renegotiate", 23),
        ("accept", 24),
        ("accept_good", 25),
        ("accept_renegotiate", 26),
        ("hits", 27),
        ("misses", 29),
        ("timeouts", 30),
        ("cache_full", 31),
    ] {
        // SAFETY: these read-only commands accept zero and a null data pointer.
        let n = unsafe { ffi::SSL_CTX_ctrl(ctx.as_ref().as_ptr(), cmd, 0, std::ptr::null_mut()) };
        stats.put(name, V::int(n));
    }
    Ok(stats)
}
