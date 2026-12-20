use super::*;
use openssl::{
    ssl::{ErrorCode, ShutdownResult, Ssl, SslRef},
    x509::verify::X509CheckFlags,
};
use std::net::IpAddr;

pub(super) fn connect(vm: &mut Vm, context: &V, opts: &V) -> Py {
    let Resource::Context(ctx) = resource(context)? else {
        return Err(ty("expected SSLContext"));
    };
    let mut ssl = Ssl::new(ctx).map_err(ssl_error)?;
    let hostname = field(opts, "host")?;
    let server = integer(opts, "server")? != 0;
    let check = integer(opts, "check")? != 0;
    if integer(opts, "pha")? != 0 {
        bridge::enable_pha(&mut ssl, server);
    }
    if server {
        if !hostname.is_none() {
            return Err(value_error(
                "server_hostname can only be specified in client mode",
            ));
        }
        ssl.set_accept_state();
        if integer(opts, "sni")? != 0 {
            sni::watch(&mut ssl)?
        }
    } else {
        ssl.set_connect_state();
        if hostname.is_none() {
            if check {
                return Err(value_error("check_hostname requires server_hostname"));
            }
        } else {
            let host = c_str(&hostname)?;
            if host.is_empty() || host.starts_with('.') {
                return Err(value_error(
                    "server_hostname cannot be an empty string or start with a leading dot",
                ));
            }
            let addr = host.parse::<IpAddr>().ok();
            if addr.is_none() {
                ssl.set_hostname(host).map_err(ssl_error)?
            }
            if check {
                let verification = ssl.param_mut();
                verification.set_hostflags(X509CheckFlags::from_bits_retain(integer(
                    opts,
                    "host_flags",
                )?
                    as u32));
                match addr {
                    Some(ip) => verification.set_ip(ip),
                    None => verification.set_host(host),
                }
                .map_err(ssl_error)?;
            }
        }
    }
    let descriptor = field(opts, "fd")?;
    let socket = if descriptor.is_none() {
        None
    } else {
        let fd = i32::try_from(descriptor.as_i64()?)
            .map_err(|_| overflow("file descriptor out of range"))?;
        Some(vm.file_handle(fd)?)
    };
    let stream = SslStream::new(
        ssl,
        Transport {
            socket,
            ..Default::default()
        },
    )
    .map_err(ssl_error)?;
    Ok(native(Resource::Connection(RefCell::new(stream))))
}

fn reply(code: i64, value: V, verify: i32, message: &str) -> V {
    V::tuple(vec![
        V::int(code),
        value,
        V::int(verify.into()),
        V::str(message),
    ])
}

pub(super) fn step(conn: &mut SslStream<Transport>, operation: &str, data: &V) -> Py {
    let result = match operation {
        "handshake" => conn.do_handshake().map(|()| V::NONE),
        "read" => {
            let n = usize::try_from(data.as_i64()?)
                .map_err(|_| value_error("size should not be negative"))?;
            if n == 0 {
                return Ok(reply(0, V::bytes(vec![]), 0, ""));
            }
            let mut buf = vec![0; n.min(65536)];
            conn.ssl_read(&mut buf).map(|used| {
                buf.truncate(used);
                V::bytes(buf)
            })
        }
        "write" => {
            let buf = bytes_data(data)?;
            if buf.is_empty() {
                return Ok(reply(0, V::int(0), 0, ""));
            }
            conn.ssl_write(&buf).map(|n| V::int(n as i64))
        }
        "shutdown" => match conn.shutdown() {
            Ok(ShutdownResult::Sent) => conn.shutdown(),
            result => result,
        }
        .map(|_| V::NONE),
        _ => return Err(value_error("invalid SSL operation")),
    };
    match result {
        Ok(output) => Ok(reply(0, output, 0, "")),
        Err(e) => {
            if e.code().as_raw() == openssl_sys::SSL_ERROR_WANT_CLIENT_HELLO_CB {
                return Ok(reply(-2, sni::request(conn.ssl())?, 0, ""));
            }
            let verification = conn.ssl().verify_result();
            let verify = verification.as_raw();
            let (code, message) = match e.code() {
                ErrorCode::WANT_READ => (2, "The operation did not complete (read)".into()),
                ErrorCode::WANT_WRITE => (3, "The operation did not complete (write)".into()),
                ErrorCode::ZERO_RETURN if operation == "read" => {
                    return Ok(reply(0, V::bytes(vec![]), 0, ""));
                }
                ErrorCode::ZERO_RETURN => (6, "TLS/SSL connection has been closed".into()),
                ErrorCode::SYSCALL => {
                    if let Some(io) = e.io_error() {
                        if let Some(code) = io.raw_os_error() {
                            return Err(os_error(io::Error::from_raw_os_error(code)));
                        }
                        return Err(fail(&io.to_string()));
                    }
                    (8, "EOF occurred in violation of protocol".into())
                }
                _ if verify != 0 => (1, verification.error_string().to_owned()),
                _ => {
                    let reason = e.to_string();
                    if reason.contains("unexpected eof while reading") {
                        (8, reason)
                    } else {
                        (1, reason)
                    }
                }
            };
            Ok(reply(code, V::NONE, verify, &message))
        }
    }
}

pub(super) fn info(ssl: &SslRef, key: &str) -> Py {
    match key {
        "pending" => Ok(V::int(ssl.pending() as i64)),
        "established" => Ok(V::bool(ssl.is_init_finished())),
        "alpn" => Ok(ssl
            .selected_alpn_protocol()
            .map_or(V::NONE, |p| V::bytes(p.to_vec()))),
        "version" => {
            if ssl.is_init_finished() {
                Ok(V::str(ssl.version_str()))
            } else {
                ok()
            }
        }
        "cipher" => Ok(ssl.current_cipher().map_or(V::NONE, |c| {
            V::tuple(vec![
                V::str(c.name()),
                V::str(c.version()),
                V::int(c.bits().secret.into()),
            ])
        })),
        "peer" => match ssl.peer_certificate() {
            Some(cert) => cert::der(&cert),
            None => ok(),
        },
        "chain" | "verified" => {
            let mut chain = Vec::new();
            // For servers, OpenSSL omits the client leaf in the unverified list.
            if key == "chain"
                && ssl.is_server()
                && let Some(leaf) = ssl.peer_certificate()
            {
                chain.push(cert::der(&leaf)?)
            }
            let certificates = if key == "verified" {
                ssl.verified_chain()
            } else {
                ssl.peer_cert_chain()
            };
            if let Some(certs) = certificates {
                for x in certs {
                    chain.push(cert::der(x)?)
                }
            }
            Ok(V::list(chain))
        }
        "binding" => {
            let mut buf = [0; 128];
            let len = if ssl.session_reused() == ssl.is_server() {
                ssl.finished(&mut buf)
            } else {
                ssl.peer_finished(&mut buf)
            };
            if len == 0 || len > buf.len() {
                return ok();
            }
            Ok(V::bytes(buf[..len].to_vec()))
        }
        "group" => Ok(bridge::selected_group(ssl)),
        "session" => Ok(session::get(ssl)),
        "reused" => Ok(V::bool(ssl.session_reused())),
        _ => Err(value_error("unknown SSL query")),
    }
}
