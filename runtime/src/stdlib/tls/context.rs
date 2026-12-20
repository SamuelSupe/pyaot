use super::*;
use openssl::{
    ssl::{
        AlpnError, SslContextBuilder, SslMethod, SslMode, SslOptions, SslVerifyMode, SslVersion,
    },
    x509::verify::X509VerifyFlags,
};
use std::path::Path;

fn version(n: i64) -> Py<Option<SslVersion>> {
    match n {
        -1 | -2 => Ok(None),
        768 => Ok(Some(SslVersion::SSL3)),
        769 => Ok(Some(SslVersion::TLS1)),
        770 => Ok(Some(SslVersion::TLS1_1)),
        771 => Ok(Some(SslVersion::TLS1_2)),
        772 => Ok(Some(SslVersion::TLS1_3)),
        _ => Err(value_error("Unsupported protocol version")),
    }
}
// ALPN callbacks must return a slice in the client's offer. Keep the
// server's preference order while checking the peer's length prefixes.
fn next(p: &mut &[u8]) -> Option<()> {
    let len = *p.first()? as usize;
    if len == 0 {
        return None;
    }
    *p = p.get(1 + len..)?;
    Some(())
}
fn select<'a>(mut server: &[u8], client: &'a [u8]) -> Option<&'a [u8]> {
    while let Some(&n) = server.first() {
        let preferred = server.get(1..=n as usize)?;
        next(&mut server)?;
        let mut offers = client;
        while let Some(&m) = offers.first() {
            let offered = offers.get(1..=m as usize)?;
            if offered == preferred {
                return Some(offered);
            }
            next(&mut offers)?;
        }
    }
    None
}

pub(super) fn build(cfg: &V) -> Py {
    let mut ctx = SslContextBuilder::new(SslMethod::tls()).map_err(ssl_error)?;
    ctx.set_session_id_context(b"Python\0").map_err(ssl_error)?;
    ctx.set_min_proto_version(version(integer(cfg, "minimum")?)?)
        .map_err(ssl_error)?;
    ctx.set_max_proto_version(version(integer(cfg, "maximum")?)?)
        .map_err(ssl_error)?;
    ctx.set_mode(
        SslMode::ACCEPT_MOVING_WRITE_BUFFER | SslMode::AUTO_RETRY | SslMode::RELEASE_BUFFERS,
    );
    let opts = SslOptions::from_bits_retain(integer(cfg, "options")? as _);
    ctx.clear_options(ctx.options() & !opts);
    ctx.set_options(opts);
    let verify = match integer(cfg, "verify")? {
        0 => SslVerifyMode::NONE,
        1 => SslVerifyMode::PEER,
        2 => SslVerifyMode::PEER | SslVerifyMode::FAIL_IF_NO_PEER_CERT,
        _ => return Err(value_error("invalid verify_mode")),
    };
    ctx.set_verify_callback(verify, distrust::verify);
    ctx.verify_param_mut()
        .set_flags(X509VerifyFlags::from_bits_retain(
            integer(cfg, "flags")? as _
        ))
        .map_err(ssl_error)?;
    ctx.set_cipher_list(c_str(&field(cfg, "ciphers")?)?)
        .map_err(|_| fail("No cipher can be selected."))?;
    let client = field(cfg, "client_sigalgs")?;
    if !client.is_none() {
        bridge::client_sigalgs(&mut ctx, c_str(&client)?)?;
    }
    let server = field(cfg, "server_sigalgs")?;
    if !server.is_none() {
        ctx.set_sigalgs_list(c_str(&server)?)
            .map_err(|_| fail("unrecognized signature algorithm"))?;
    }
    let dh = field(cfg, "dh")?;
    if !dh.is_none() {
        let params = openssl::dh::Dh::params_from_pem(&bytes_data(&dh)?).map_err(ssl_error)?;
        ctx.set_tmp_dh(&params).map_err(ssl_error)?;
    }
    let groups = field(cfg, "groups")?;
    if !groups.is_none() {
        ctx.set_groups_list(c_str(&groups)?)
            .map_err(|_| fail("unrecognized group"))?
    }
    let suites = field(cfg, "suites")?;
    if !suites.is_none() {
        ctx.set_ciphersuites(c_str(&suites)?).map_err(ssl_error)?
    }
    let tickets = usize::try_from(integer(cfg, "tickets")?)
        .map_err(|_| value_error("value must be non-negative"))?;
    ctx.set_num_tickets(tickets).map_err(ssl_error)?;
    sni::install(&mut ctx);
    for entry in items(&field(cfg, "roots")?)? {
        let cert = X509::from_der(&bytes_data(entry)?).map_err(ssl_error)?;
        ctx.cert_store_mut().add_cert(cert).map_err(ssl_error)?;
    }
    for path in items(&field(cfg, "paths")?)? {
        ctx.load_verify_locations(None, Some(Path::new(c_str(path)?)))
            .map_err(ssl_error)?;
    }
    let identity = field(cfg, "identity")?;
    if !identity.is_none() {
        let Resource::Credentials(certs, key) = resource(&identity)? else {
            return Err(ty("expected TLS identity"));
        };
        ctx.set_certificate(&certs[0]).map_err(ssl_error)?;
        for cert in &certs[1..] {
            ctx.add_extra_chain_cert(cert.clone()).map_err(ssl_error)?
        }
        ctx.set_private_key(key).map_err(ssl_error)?;
        ctx.check_private_key().map_err(ssl_error)?;
    }
    let alpn = bytes_data(&field(cfg, "alpn")?)?;
    if !alpn.is_empty() {
        let mut wire = alpn.as_slice();
        while !wire.is_empty() {
            next(&mut wire).ok_or_else(|| value_error("invalid ALPN protocol list"))?;
        }
        ctx.set_alpn_protos(&alpn).map_err(ssl_error)?;
        ctx.set_alpn_select_callback(move |_, client| {
            select(&alpn, client).ok_or(AlpnError::NOACK)
        });
    }
    Ok(native(Resource::Context(ctx.build())))
}
