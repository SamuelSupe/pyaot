use super::*;
use foreign_types::ForeignTypeRef;
use openssl::{
    nid::Nid,
    x509::{GeneralNameRef, X509NameRef, X509Ref},
};
use std::net::{Ipv4Addr, Ipv6Addr};

pub(super) fn credentials(args: &[V]) -> Py {
    let chain = X509::stack_from_pem(&bytes_data(&args[0])?)
        .map_err(|e| fail(&format!("PEM routines: {e}")))?;
    let Some(leaf) = chain.first() else {
        return Err(fail("PEM routines: no certificate found"));
    };
    let data = bytes_data(&args[1])?;
    let pass = if args[2].is_none() {
        None
    } else {
        Some(bytes_data(&args[2])?)
    };
    if pass.as_ref().is_some_and(|p| p.len() > 1023) {
        return Err(value_error("password cannot be longer than 1023 bytes"));
    }
    // Always provide a non-interactive callback, even for a passwordless key.
    let mut asked = false;
    let key = PKey::private_key_from_pem_callback(&data, |buf| {
        asked = true;
        let Some(p) = pass.as_ref().filter(|p| p.len() <= buf.len()) else {
            return Ok(0);
        };
        buf[..p.len()].copy_from_slice(p);
        Ok(p.len())
    });
    if asked && pass.is_none() && key.is_err() {
        // Invoke a Python password provider only after OpenSSL has returned
        // and only when the selected PEM key actually asks for a password.
        return ok();
    }
    let private = key.map_err(|e| fail(&format!("PEM routines: {e}")))?;
    if !leaf.public_key().map_err(ssl_error)?.public_eq(&private) {
        return Err(fail("[X509: KEY_VALUES_MISMATCH] key values mismatch"));
    }
    Ok(native(Resource::Credentials(chain, private)))
}
pub(super) fn der(x: &X509Ref) -> Py {
    Ok(V::bytes(x.to_der().map_err(ssl_error)?))
}
pub(super) fn parse(value: &V, pem: bool) -> Py {
    let data = bytes_data(value)?;
    if pem {
        let certs = X509::stack_from_pem(&data).map_err(ssl_error)?;
        if certs.is_empty() {
            return Err(fail("no start line: cadata does not contain a certificate"));
        }
        return Ok(V::list(certs.iter().map(|x| der(x)).collect::<Py<_>>()?));
    }
    // A cadata buffer may concatenate several DER certificates. Require
    // each decoded certificate to consume a complete canonical prefix.
    let mut input = data.as_slice();
    let mut certs = Vec::new();
    while !input.is_empty() {
        let cert = X509::from_der(input)
            .map_err(|_| fail("not enough data: cadata does not contain a certificate"))?;
        let encoded = cert.to_der().map_err(ssl_error)?;
        if encoded.is_empty() || !input.starts_with(&encoded) {
            return Err(fail("invalid certificate encoding"));
        }
        input = &input[encoded.len()..];
        certs.push(V::bytes(encoded));
    }
    if certs.is_empty() {
        return Err(fail(
            "not enough data: cadata does not contain a certificate",
        ));
    }
    Ok(V::list(certs))
}
fn name(value: &X509NameRef) -> Py {
    let mut result = Vec::new();
    for part in value.entries() {
        let key = part
            .object()
            .nid()
            .long_name()
            .map(String::from)
            .unwrap_or_else(|_| part.object().to_string());
        let data = part.data().to_string().map_err(ssl_error)?;
        result.push(V::tuple(vec![V::tuple(vec![V::str(key), V::str(data)])]));
    }
    Ok(V::tuple(result))
}
fn alt(entry: &GeneralNameRef) -> Py<Option<V>> {
    let (kind, value) = if let Some(host) = entry.dnsname() {
        ("DNS", V::str(host))
    } else if let Some(mail) = entry.email() {
        ("email", V::str(mail))
    } else if let Some(uri) = entry.uri() {
        ("URI", V::str(uri))
    } else if let Some(ip) = entry.ipaddress() {
        let addr = match ip.len() {
            4 => Ipv4Addr::from(<[u8; 4]>::try_from(ip).unwrap()).to_string(),
            16 => Ipv6Addr::from(<[u8; 16]>::try_from(ip).unwrap())
                .segments()
                .iter()
                .map(|seg| format!("{seg:X}"))
                .collect::<Vec<_>>()
                .join(":"),
            _ => return Ok(None),
        };
        ("IP Address", V::str(addr))
    } else if let Some(dn) = entry.directory_name() {
        ("DirName", name(dn)?)
    } else {
        // SAFETY: GeneralNameRef owns this borrow. The GEN_RID tag is
        // the OpenSSL discriminant for an ASN1_OBJECT in the union.
        let raw = unsafe { &*entry.as_ptr() };
        match raw.type_ {
            openssl_sys::GEN_RID if !raw.d.is_null() => {
                let oid = unsafe { openssl::asn1::Asn1ObjectRef::from_ptr(raw.d.cast()) };
                ("Registered ID", V::str(oid.to_string()))
            }
            openssl_sys::GEN_OTHERNAME => ("othername", V::str("<unsupported>")),
            _ => return Ok(None),
        }
    };
    Ok(Some(V::tuple(vec![V::str(kind), value])))
}
pub(super) fn info(value: &V) -> Py {
    let cert = X509::from_der(&bytes_data(value)?).map_err(ssl_error)?;
    let result = V::dict();
    result.put("subject", name(cert.subject_name())?);
    result.put("issuer", name(cert.issuer_name())?);
    let serial = cert
        .serial_number()
        .to_bn()
        .and_then(|s| s.to_hex_str())
        .map_err(ssl_error)?
        .to_string();
    result.put(
        "serialNumber",
        V::str(if serial == "0" { "00" } else { &serial }),
    );
    result.put("version", V::int(i64::from(cert.version()) + 1));
    result.put("notBefore", V::str(cert.not_before().to_string()));
    result.put("notAfter", V::str(cert.not_after().to_string()));
    if let Some(names) = cert.subject_alt_names() {
        let mut alts = Vec::new();
        for entry in &names {
            if let Some(item) = alt(entry)? {
                alts.push(item)
            }
        }
        result.put("subjectAltName", V::tuple(alts));
    }
    if let Some(entries) = cert.authority_info() {
        for (kind, key) in [(Nid::AD_OCSP, "OCSP"), (Nid::AD_CA_ISSUERS, "caIssuers")] {
            let urls: Vec<_> = entries
                .iter()
                .filter(|e| e.method().nid() == kind)
                .filter_map(|e| e.location().uri().map(V::str))
                .collect();
            if !urls.is_empty() {
                result.put(key, V::tuple(urls))
            }
        }
    }
    if let Some(points) = cert.crl_distribution_points() {
        let mut urls = Vec::new();
        for point in &points {
            if let Some(names) = point.distpoint().and_then(|p| p.fullname()) {
                urls.extend(names.iter().filter_map(|e| e.uri().map(V::str)));
            }
        }
        if !urls.is_empty() {
            result.put("crlDistributionPoints", V::tuple(urls))
        }
    }
    Ok(result)
}
