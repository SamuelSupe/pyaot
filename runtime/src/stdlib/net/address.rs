use super::*;
use std::ffi::{CStr, CString};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use std::ptr;

pub(super) fn to_value(addr: &SockAddr) -> V {
    match addr.as_socket() {
        Some(SocketAddr::V4(a)) => V::tuple(vec![V::str(a.ip().to_string()), num(a.port())]),
        Some(SocketAddr::V6(a)) => V::tuple(vec![
            V::str(a.ip().to_string()),
            num(a.port()),
            num(a.flowinfo()),
            num(a.scope_id()),
        ]),
        None if addr.is_unix() => {
            if let Some(ns) = addr.as_abstract_namespace() {
                let mut name = vec![0];
                name.extend(ns);
                V::bytes(name)
            } else {
                V::str(
                    addr.as_pathname()
                        .map(|p| codec::os_decode(p.as_os_str().as_encoded_bytes()))
                        .unwrap_or_default(),
                )
            }
        }
        None => V::NONE,
    }
}
pub(super) fn from_value(vm: &mut Vm, value: &V) -> Py<SockAddr> {
    if let Some(Obj::Tuple(fields)) = value.storage().obj() {
        if !matches!(fields.len(), 2 | 4) {
            return Err(ty("expected an IPv4 or IPv6 address"));
        }
        let host = fields[0].as_str()?;
        let port =
            u16::try_from(fields[1].as_i64()?).map_err(|_| overflow("port must be 0-65535"))?;
        if fields.len() == 2 {
            let ip = host
                .parse::<Ipv4Addr>()
                .map_err(|_| value_error("invalid IPv4 address"))?;
            Ok(SocketAddrV4::new(ip, port).into())
        } else {
            let ip = host
                .parse::<Ipv6Addr>()
                .map_err(|_| value_error("invalid IPv6 address"))?;
            let flow =
                u32::try_from(fields[2].as_i64()?).map_err(|_| overflow("invalid flowinfo"))?;
            if flow > 0xfffff {
                return Err(overflow("flowinfo must be 0-1048575"));
            }
            let scope =
                u32::try_from(fields[3].as_i64()?).map_err(|_| overflow("invalid scope id"))?;
            Ok(SocketAddrV6::new(ip, port, flow, scope).into())
        }
    } else {
        // socket2 checks the encoded byte length, reserving a terminator
        // only for filesystem names. Expose Python's address error.
        SockAddr::unix(vm.path(value)?).map_err(|e| {
            if e.kind() == io::ErrorKind::InvalidInput {
                err("OSError", "AF_UNIX path too long")
            } else {
                os_error(e)
            }
        })
    }
}
unsafe extern "C" {
    fn inet_aton(text: *const libc::c_char, addr: *mut libc::in_addr) -> libc::c_int;
    fn inet_pton(
        family: libc::c_int,
        text: *const libc::c_char,
        addr: *mut libc::c_void,
    ) -> libc::c_int;
    fn inet_ntop(
        family: libc::c_int,
        addr: *const libc::c_void,
        text: *mut libc::c_char,
        size: libc::socklen_t,
    ) -> *const libc::c_char;
}

pub(super) fn inet(n: &str, args: &[V]) -> Py {
    let text = |value: &V| {
        CString::new(value.as_str()?).map_err(|_| value_error("embedded null character"))
    };
    if n == "inet_aton" {
        let s = text(&args[0])?;
        let mut ip = libc::in_addr { s_addr: 0 };
        // SAFETY: inet_aton writes one in_addr, in network byte order.
        if unsafe { inet_aton(s.as_ptr(), &mut ip) } == 0 {
            return Err(err(
                "OSError",
                "illegal IP address string passed to inet_aton",
            ));
        }
        return Ok(V::bytes(ip.s_addr.to_ne_bytes().to_vec()));
    }
    let family = number(&args[0])?;
    let width = match family {
        libc::AF_INET => 4,
        libc::AF_INET6 => 16,
        _ if n == "inet_ntop" => return Err(value_error("unknown address family")),
        _ => return Err(fd_error(libc::EAFNOSUPPORT)),
    };
    if n == "inet_pton" {
        let s = text(&args[1])?;
        let mut data = vec![0u8; width];
        // SAFETY: width matches the validated family. Input is NUL-terminated.
        if unsafe { inet_pton(family, s.as_ptr(), data.as_mut_ptr().cast()) } != 1 {
            return Err(err(
                "OSError",
                "illegal IP address string passed to inet_pton",
            ));
        }
        Ok(V::bytes(data))
    } else {
        let data = methods::binary::bytes_data(&args[1])?;
        if data.len() != width {
            return Err(value_error("invalid length of packed IP address string"));
        }
        let mut output = [0 as libc::c_char; 46];
        // SAFETY: data has the checked address size and the output covers
        // INET6_ADDRSTRLEN including the NUL written on success.
        let result = unsafe {
            inet_ntop(
                family,
                data.as_ptr().cast(),
                output.as_mut_ptr(),
                output.len() as _,
            )
        };
        if result.is_null() {
            return Err(os_error(io::Error::last_os_error()));
        }
        Ok(V::str(unsafe { CStr::from_ptr(result) }.to_string_lossy()))
    }
}

fn reverse_address(vm: &mut Vm, value: &V) -> Py<SockAddr> {
    let Some(Obj::Tuple(fields)) = value.storage().obj() else {
        return Err(ty("getnameinfo() argument 1 must be a tuple"));
    };
    if !(2..=4).contains(&fields.len()) {
        return Err(ty("getnameinfo(): illegal sockaddr argument"));
    }
    let node =
        CString::new(fields[0].as_str()?).map_err(|_| value_error("embedded null character"))?;
    let port = i32::try_from(vm.index(&fields[1])?).map_err(|_| overflow("port out of range"))?;
    let service = CString::new(port.to_string()).unwrap();
    let mut optional = |at| -> Py<u32> {
        if let Some(n) = fields.get(at) {
            return Ok((vm.index_integer(n)? & BigInt::from(u32::MAX))
                .to_u32()
                .unwrap());
        }
        Ok(0)
    };
    let flow = optional(2)?;
    let scope = optional(3)?;
    if flow > 0xfffff {
        return Err(overflow("getnameinfo(): flowinfo must be 0-1048575."));
    }
    vm.audit("socket.getnameinfo", std::slice::from_ref(value))?;
    // Numeric validation must never cause a forward DNS lookup. Only the
    // reverse lookup is handed off to a worker by the async entry point.
    let validated = addresses(
        Some(node),
        Some(service),
        [libc::AF_UNSPEC, libc::SOCK_DGRAM, 0, libc::AI_NUMERICHOST],
    )
    .map_err(os_error)?;
    let Answer::Addresses(mut entries) = validated else {
        let module = vm.import("_socket")?;
        vm.call_method(&module, "_resolved", &[reply(Ok(validated))?])?;
        return Err(err("OSError", "invalid socket address"));
    };
    if entries.len() != 1 {
        return Err(err("OSError", "sockaddr resolved to multiple addresses"));
    }
    let addr = entries.pop().unwrap().4;
    match addr.as_socket() {
        Some(SocketAddr::V4(_)) if fields.len() != 2 => {
            Err(err("OSError", "IPv4 sockaddr must be 2 tuple"))
        }
        Some(SocketAddr::V6(mut a)) => {
            a.set_scope_id(scope);
            a.set_flowinfo(flow);
            Ok(a.into())
        }
        _ => Ok(addr),
    }
}

pub(super) enum Query {
    Forward {
        node: Option<CString>,
        service: Option<CString>,
        hints: [i32; 4],
    },
    Reverse(SockAddr, i32),
}
pub(super) enum Answer {
    Addresses(Vec<(i32, i32, i32, String, SockAddr)>),
    Names(String, String),
    LookupError(i32),
}
impl Query {
    pub(super) fn new(vm: &mut Vm, args: &[V]) -> Py<Self> {
        if args.len() == 2 {
            let flags =
                i32::try_from(vm.index(&args[1])?).map_err(|_| overflow("flags out of range"))?;
            return Ok(Self::Reverse(reverse_address(vm, &args[0])?, flags));
        }
        Ok(Self::Forward {
            node: cstring(&args[0])?,
            service: cstring(&args[1])?,
            hints: [
                number(&args[2])?,
                number(&args[3])?,
                number(&args[4])?,
                number(&args[5])?,
            ],
        })
    }
    // The worker may access only owned native values. Python conversions,
    // exception construction and notification all run on the owner thread.
    pub(super) fn run(self) -> io::Result<Answer> {
        match self {
            Self::Forward {
                node,
                service,
                hints,
            } => addresses(node, service, hints),
            Self::Reverse(addr, flags) => nameinfo(&addr, flags),
        }
    }
}
fn failed(code: i32) -> io::Result<Answer> {
    if code == libc::EAI_SYSTEM {
        Err(io::Error::last_os_error())
    } else {
        Ok(Answer::LookupError(code))
    }
}
pub(super) fn reply(result: io::Result<Answer>) -> Py {
    let (code, value) = match result.map_err(os_error)? {
        Answer::LookupError(code) => (code, V::NONE),
        Answer::Names(host, port) => (0, V::tuple(vec![V::str(host), V::str(port)])),
        Answer::Addresses(rows) => (
            0,
            V::list(
                rows.into_iter()
                    .map(|(family, kind, protocol, name, addr)| {
                        V::tuple(vec![
                            num(family),
                            num(kind),
                            num(protocol),
                            V::str(name),
                            to_value(&addr),
                        ])
                    })
                    .collect(),
            ),
        ),
    };
    let message = if code == 0 {
        V::NONE
    } else {
        // SAFETY: Linux gai_strerror returns a static NUL-terminated message.
        V::str(unsafe { CStr::from_ptr(libc::gai_strerror(code)) }.to_string_lossy())
    };
    Ok(V::tuple(vec![num(code), message, value]))
}
fn cstring(value: &V) -> Py<Option<CString>> {
    if value.is_none() {
        return Ok(None);
    }
    let bytes = if value.is_buffer() {
        methods::binary::bytes_data(value)?
    } else {
        value.as_str()?.as_bytes().to_vec()
    };
    Ok(Some(
        CString::new(bytes).map_err(|_| value_error("embedded null character"))?,
    ))
}
fn addresses(
    node: Option<CString>,
    service: Option<CString>,
    [ai_family, ai_socktype, ai_protocol, ai_flags]: [i32; 4],
) -> io::Result<Answer> {
    let hints = libc::addrinfo {
        ai_family,
        ai_socktype,
        ai_protocol,
        ai_flags,
        ai_addrlen: 0,
        ai_addr: ptr::null_mut(),
        ai_canonname: ptr::null_mut(),
        ai_next: ptr::null_mut(),
    };
    let mut head = ptr::null_mut();
    let opt = |s: &Option<CString>| s.as_ref().map_or(ptr::null(), |x| x.as_ptr());
    // SAFETY: CStrings and hints stay alive across getaddrinfo. The returned
    // list is only traversed on success and freed once, with no user callbacks.
    let status = unsafe { libc::getaddrinfo(opt(&node), opt(&service), &hints, &mut head) };
    if status != 0 {
        return failed(status);
    }
    let mut list = vec![];
    let mut cursor = head;
    while !cursor.is_null() {
        let cur = unsafe { &*cursor };
        cursor = cur.ai_next;
        let len = cur.ai_addrlen as usize;
        let expected = match cur.ai_family {
            libc::AF_INET => std::mem::size_of::<libc::sockaddr_in>(),
            libc::AF_INET6 => std::mem::size_of::<libc::sockaddr_in6>(),
            _ => continue,
        };
        if cur.ai_addr.is_null() || len != expected {
            continue;
        }
        // SAFETY: length is verified against the concrete family above and
        // fits sockaddr_storage. getaddrinfo owns both source pointers.
        let copy = unsafe {
            SockAddr::try_init(|p, size| {
                ptr::copy_nonoverlapping(cur.ai_addr.cast::<u8>(), p.cast::<u8>(), len);
                *size = cur.ai_addrlen;
                Ok(())
            })
        };
        if let Ok((_, addr)) = copy {
            let name = if cur.ai_canonname.is_null() {
                String::new()
            } else {
                unsafe { CStr::from_ptr(cur.ai_canonname) }
                    .to_string_lossy()
                    .into_owned()
            };
            list.push((cur.ai_family, cur.ai_socktype, cur.ai_protocol, name, addr));
        }
    }
    if !head.is_null() {
        unsafe {
            libc::freeaddrinfo(head);
        }
    }
    Ok(Answer::Addresses(list))
}

fn nameinfo(addr: &SockAddr, flags: i32) -> io::Result<Answer> {
    let mut host = [0i8; 1025];
    let mut port = [0i8; 64];
    // SAFETY: the address is owned, the two arrays are writable, and a
    // successful getnameinfo call includes both terminating NULs.
    let code = unsafe {
        libc::getnameinfo(
            addr.as_ptr().cast(),
            addr.len(),
            host.as_mut_ptr().cast(),
            host.len() as _,
            port.as_mut_ptr().cast(),
            port.len() as _,
            flags,
        )
    };
    if code != 0 {
        return failed(code);
    }
    let text = |buf: &[i8]| {
        unsafe { CStr::from_ptr(buf.as_ptr().cast()) }
            .to_string_lossy()
            .into_owned()
    };
    Ok(Answer::Names(text(&host), text(&port)))
}
