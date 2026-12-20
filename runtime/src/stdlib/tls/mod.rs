//! TLS framing, verification, and key handling are delegated to OpenSSL.
//! Handles own no Python references. A socket uses the descriptor table's
//! shared slot, so a closed descriptor cannot be mistaken for a new socket.
use super::*;
use crate::methods::binary::bytes_data;
use openssl::{
    error::ErrorStack,
    pkey::{PKey, Private},
    ssl::{SslContext, SslStream},
    x509::X509,
};
use std::{
    collections::VecDeque,
    fs::File,
    io::{self, Read, Write},
};

mod bridge;
mod cert;
mod context;
mod distrust;
mod session;
mod sni;
mod stream;

pub enum Resource {
    Credentials(Vec<X509>, PKey<Private>),
    Context(SslContext),
    Session(openssl::ssl::SslSession, SslContext),
    Connection(RefCell<SslStream<Transport>>),
}

type SocketFile = Rc<RefCell<Option<File>>>;
#[derive(Default)]
pub struct Transport {
    socket: Option<SocketFile>,
    incoming: VecDeque<u8>,
    outgoing: Vec<u8>,
    eof: bool,
}
fn bad_fd() -> io::Error {
    io::Error::from_raw_os_error(libc::EBADF)
}
impl Read for Transport {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(fd) = &self.socket {
            return fd.borrow().as_ref().ok_or_else(bad_fd)?.read(buf);
        }
        if self.incoming.is_empty() && !self.eof && !buf.is_empty() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.incoming.read(buf)
    }
}
impl Write for Transport {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(fd) = &self.socket {
            return fd.borrow().as_ref().ok_or_else(bad_fd)?.write(buf);
        }
        self.outgoing.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn native(value: Resource) -> V {
    V::new(Obj::Tls(Box::new(value)))
}
fn resource(v: &V) -> Py<&Resource> {
    match v.obj() {
        Some(Obj::Tls(s)) => Ok(s.as_ref()),
        _ => Err(ty("expected a native TLS handle")),
    }
}
fn ssl_error(e: ErrorStack) -> V {
    err("OSError", e.to_string())
}
fn fail(message: &str) -> V {
    err("OSError", message)
}
fn field(o: &V, key: &str) -> Py {
    o.attr(key)
        .ok_or_else(|| ty(format!("Missing TLS option: {key}")))
}
fn integer(o: &V, key: &str) -> Py<i64> {
    field(o, key)?.storage().as_i64()
}
fn c_str(v: &V) -> Py<&str> {
    let value = v.as_str()?;
    if value.contains('\0') {
        return Err(value_error("embedded null character"));
    }
    Ok(value)
}
fn items(value: &V) -> Py<&[V]> {
    match value.obj() {
        Some(Obj::Tuple(t)) => Ok(t),
        _ => Err(ty("TLS option must be a tuple")),
    }
}

pub(super) fn init(attrs: &V) {
    export(
        attrs,
        "_tls",
        "credentials certificates cert_info is_ca context ciphers groups sigalgs security_level connect session_stats set_session set_context sni_result callback_error post_auth step info feed drain rand_bytes rand_status rand_add",
    );
    attrs.put("version", V::str(openssl::version::version()));
    attrs.put("version_number", V::int(openssl::version::number()));
}

pub(super) fn call(vm: &mut Vm, name: &str, args: &[V], kw: &Kw) -> Py {
    no_kw(name, kw)?;
    let count = match name {
        "rand_status" | "sigalgs" => 0,
        "connect" | "callback_error" | "sni_result" | "set_context" | "rand_add" => 2,
        "credentials" | "step" | "feed" => 3,
        "certificates" | "info" | "set_session" | "groups" => 2,
        _ => 1,
    };
    arity(name, args, count, count)?;
    match name {
        "credentials" => cert::credentials(args),
        "certificates" => cert::parse(&args[0], args[1].as_i64()? != 0),
        "cert_info" => cert::info(&args[0]),
        "context" => context::build(&args[0]),
        "is_ca" => bridge::is_ca(&args[0]),
        "ciphers" => bridge::ciphers(&args[0]),
        "groups" => bridge::groups(&args[0], vm.truth(&args[1])?),
        "sigalgs" => bridge::sigalgs(),
        "security_level" => {
            let Resource::Context(ctx) = resource(&args[0])? else {
                return Err(ty("expected SSLContext"));
            };
            Ok(V::int(ctx.security_level().into()))
        }
        "session_stats" => session::stats(&args[0]),
        "connect" => stream::connect(vm, &args[0], &args[1]),
        "callback_error" => {
            vm.unraisable(
                "Exception ignored in ssl servername callback",
                &args[0],
                &args[1],
            );
            ok()
        }
        "rand_status" => Ok(V::bool(unsafe { openssl_sys::RAND_status() } == 1)),
        "rand_add" => {
            let bytes = bytes_data(&args[0])?;
            let n = i32::try_from(bytes.len()).map_err(|_| overflow("data is too large"))?;
            let entropy = args[1].as_f64()?;
            // SAFETY: bytes owns the full buffer until RAND_add returns.
            unsafe { openssl_sys::RAND_add(bytes.as_ptr().cast(), n, entropy) }
            ok()
        }
        "rand_bytes" => {
            let count = usize::try_from(args[0].as_i64()?)
                .map_err(|_| value_error("num must be positive"))?;
            if count > i32::MAX as usize {
                return Err(overflow("num is too large"));
            }
            let mut buf = Vec::new();
            buf.py_reserve_exact(count)?;
            buf.resize(count, 0);
            openssl::rand::rand_bytes(&mut buf).map_err(ssl_error)?;
            Ok(V::bytes(buf))
        }
        _ => {
            let Resource::Connection(c) = resource(&args[0])? else {
                return Err(ty("expected a TLS connection"));
            };
            let mut conn = c
                .try_borrow_mut()
                .map_err(|_| err("RuntimeError", "reentrant SSL operation"))?;
            match name {
                "feed" => {
                    let io = conn.get_mut();
                    if io.socket.is_some() {
                        return Err(value_error("not a memory BIO"));
                    }
                    let data = bytes_data(&args[1])?;
                    if io.eof && !data.is_empty() {
                        return Err(fail("cannot write after EOF"));
                    }
                    io.incoming.extend(data);
                    io.eof |= args[2].as_i64()? != 0;
                    ok()
                }
                "drain" => Ok(V::bytes(std::mem::take(&mut conn.get_mut().outgoing))),
                "post_auth" => bridge::request_auth(&mut conn),
                "sni_result" => sni::decide(conn.ssl(), &args[1]),
                "set_context" => sni::set_context(&mut conn, &args[1]),
                "set_session" => session::set(&mut conn, &args[1]),
                "step" => stream::step(&mut conn, args[1].as_str()?, &args[2]),
                "info" => stream::info(conn.ssl(), args[1].as_str()?),
                _ => Err(value_error("unknown native TLS operation")),
            }
        }
    }
}
