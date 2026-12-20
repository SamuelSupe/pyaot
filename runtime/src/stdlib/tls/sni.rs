//! Pause the handshake before certificate selection. The OpenSSL callback
//! never runs application code, retains a Python object, or borrows the VM.
use super::*;
use foreign_types::ForeignTypeRef;
use openssl::{
    ex_data::Index,
    ssl::{Ssl, SslContextBuilder, SslRef},
};
use openssl_sys as ffi;
use std::sync::{Mutex, OnceLock};

enum Hello {
    Initial,
    Waiting(Option<Vec<u8>>),
    Accepted,
    Rejected(u8),
}
type Slot = Index<Ssl, Mutex<Hello>>;
static INDEX: OnceLock<Result<Slot, ErrorStack>> = OnceLock::new();

fn index() -> Py<Slot> {
    INDEX
        .get_or_init(Ssl::new_ex_index)
        .as_ref()
        .copied()
        .map_err(|e| fail(&e.to_string()))
}

pub(super) fn install(ctx: &mut SslContextBuilder) {
    // SAFETY: the function has static lifetime, takes no user data and only
    // examines state on the SSL whose handshake invoked it.
    unsafe { ffi::SSL_CTX_set_client_hello_cb(ctx.as_ptr(), Some(on_hello), std::ptr::null_mut()) }
}

pub(super) fn watch(ssl: &mut Ssl) -> Py<()> {
    ssl.set_ex_data(index()?, Mutex::new(Hello::Initial));
    Ok(())
}

// ServerNameList carries one length-prefixed host_name. Reject malformed
// input before passing any bytes to the application. OpenSSL still validates
// the full extension on resume.
fn parse_name(bytes: &[u8]) -> Option<Vec<u8>> {
    let &[a, b, 0, c, d, ref name @ ..] = bytes else {
        return None;
    };
    if usize::from(u16::from_be_bytes([a, b])) != bytes.len() - 2
        || usize::from(u16::from_be_bytes([c, d])) != name.len()
        || name.is_empty()
        || name.len() > 255
        || name.contains(&0)
    {
        return None;
    }
    Some(name.to_vec())
}

unsafe extern "C" fn on_hello(raw: *mut ffi::SSL, alert: *mut i32, _: *mut libc::c_void) -> i32 {
    // SAFETY: OpenSSL supplies a live connection and writable alert pointer
    // throughout this call. No ex_data references or input buffers escape it.
    let ssl = unsafe { SslRef::from_ptr(raw) };
    let Some(Ok(slot)) = INDEX.get() else {
        return ffi::SSL_CLIENT_HELLO_SUCCESS;
    };
    let Some(state) = ssl.ex_data(*slot) else {
        return ffi::SSL_CLIENT_HELLO_SUCCESS;
    };
    let Ok(mut state) = state.lock() else {
        return ffi::SSL_CLIENT_HELLO_ERROR;
    };
    match *state {
        Hello::Initial => {
            let mut data = std::ptr::null();
            let mut n = 0;
            // SAFETY: get0_ext borrows the current ClientHello. Its storage
            // belongs to SSL and we copy the name before returning RETRY.
            let name = if unsafe { ffi::SSL_client_hello_get0_ext(raw, 0, &mut data, &mut n) } == 1
            {
                let valid = if data.is_null() || n > u16::MAX as usize {
                    None
                } else {
                    parse_name(unsafe { std::slice::from_raw_parts(data, n) })
                };
                if valid.is_none() {
                    unsafe { *alert = ffi::SSL_AD_DECODE_ERROR };
                    return ffi::SSL_CLIENT_HELLO_ERROR;
                }
                valid
            } else {
                None
            };
            *state = Hello::Waiting(name);
            ffi::SSL_CLIENT_HELLO_RETRY
        }
        Hello::Waiting(_) => ffi::SSL_CLIENT_HELLO_RETRY,
        Hello::Accepted => ffi::SSL_CLIENT_HELLO_SUCCESS,
        Hello::Rejected(code) => {
            unsafe { *alert = i32::from(code) };
            ffi::SSL_CLIENT_HELLO_ERROR
        }
    }
}

fn waiting(ssl: &SslRef) -> Py<std::sync::MutexGuard<'_, Hello>> {
    let state = ssl
        .ex_data(index()?)
        .ok_or_else(|| fail("no SNI callback configured"))?;
    let guard = state.lock().map_err(|_| fail("SNI callback failed"))?;
    if !matches!(*guard, Hello::Waiting(_)) {
        return Err(fail("no SNI callback pending"));
    }
    Ok(guard)
}

pub(super) fn request(ssl: &SslRef) -> Py {
    match &*waiting(ssl)? {
        Hello::Waiting(Some(name)) => Ok(V::bytes(name.clone())),
        _ => ok(),
    }
}

pub(super) fn decide(ssl: &SslRef, alert: &V) -> Py {
    let outcome = if alert.is_none() {
        Hello::Accepted
    } else {
        let code = u8::try_from(alert.as_i64()?).map_err(|_| value_error("invalid alert code"))?;
        Hello::Rejected(code)
    };
    *waiting(ssl)? = outcome;
    ok()
}

pub(super) fn set_context(conn: &mut SslStream<Transport>, ctx: &V) -> Py {
    let Resource::Context(ctx) = resource(ctx)? else {
        return Err(ty("The value must be a SSLContext"));
    };
    // SAFETY: the stream is exclusively borrowed and no OpenSSL callback is
    // active. SSL_set_SSL_CTX acquires its own reference on success.
    if unsafe { ffi::SSL_set_SSL_CTX(conn.ssl().as_ptr(), ctx.as_ref().as_ptr()) }.is_null() {
        return Err(ssl_error(ErrorStack::get()));
    }
    ok()
}
