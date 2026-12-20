//! Socket primitives. All descriptors enter the same table as regular files
//! and pipes, so poll, the event loop, and socket objects see the same state.
use super::*;
use socket2::{SockAddr, SockRef, Socket};
use std::{
    fs::File,
    io,
    net::Shutdown,
    os::fd::{AsRawFd, OwnedFd},
};
mod address;
mod jobs;
mod lookup;
mod message;
pub(crate) use jobs::IoWorkers;

pub(super) fn init(attrs: &V) {
    export(
        attrs,
        "_net",
        "open pair bind connect listen accept shutdown getsockname getpeername send sendto sendmsg recv recvfrom recvmsg getsockopt setsockopt _freeze_type if_nameindex if_nametoindex if_indextoname getprotobyname getservbyname getservbyport inet_aton inet_ntop inet_pton getaddrinfo getnameinfo start_addrinfo start_nameinfo start_file_read finish_io cancel_io",
    );
    macro_rules! constants{
        ($($name:ident),* $(,)?)=>{$(attrs.put(stringify!($name),num(libc::$name));)*};
    }
    for (name, level) in [
        ("SOL_TCP", libc::IPPROTO_TCP),
        ("SOL_UDP", libc::IPPROTO_UDP),
        ("SOL_IP", libc::IPPROTO_IP),
    ] {
        attrs.put(name, num(level));
    }
    attrs.put("IPV6_JOIN_GROUP", num(libc::IPV6_ADD_MEMBERSHIP));
    attrs.put("IPV6_LEAVE_GROUP", num(libc::IPV6_DROP_MEMBERSHIP));
    constants!(
        AF_UNSPEC,
        AF_UNIX,
        AF_INET,
        AF_INET6,
        SOCK_DGRAM,
        SOCK_STREAM,
        SOCK_SEQPACKET,
        SOCK_RAW,
        SOCK_RDM,
        SOCK_NONBLOCK,
        SOCK_CLOEXEC,
        IPPROTO_IP,
        IPPROTO_IPV6,
        IPPROTO_TCP,
        IPPROTO_UDP,
        IPPROTO_ICMP,
        IPPROTO_ICMPV6,
        IPPROTO_IGMP,
        IPPROTO_IPIP,
        IPPROTO_GRE,
        IPPROTO_SCTP,
        IPPROTO_UDPLITE,
        IPPROTO_RAW,
        IPPROTO_ESP,
        IPPROTO_AH,
        IPPROTO_MPTCP,
        IPPROTO_HOPOPTS,
        IPPROTO_ROUTING,
        IPPROTO_FRAGMENT,
        IPPROTO_DSTOPTS,
        IPPROTO_NONE,
        SOL_SOCKET,
        SO_REUSEADDR,
        SO_REUSEPORT,
        SO_LINGER,
        SO_BROADCAST,
        SO_KEEPALIVE,
        SO_SNDBUF,
        SO_RCVBUF,
        SO_ERROR,
        SO_TYPE,
        SO_DOMAIN,
        SO_PROTOCOL,
        SO_ACCEPTCONN,
        SO_RCVTIMEO,
        SO_SNDTIMEO,
        SO_PEERCRED,
        SO_PASSCRED,
        SO_PASSSEC,
        SCM_RIGHTS,
        SCM_CREDENTIALS,
        SO_BINDTODEVICE,
        SO_PRIORITY,
        SO_DONTROUTE,
        SO_OOBINLINE,
        SO_RCVLOWAT,
        SO_SNDLOWAT,
        SO_RCVBUFFORCE,
        SO_SNDBUFFORCE,
        SO_MARK,
        SO_PEERSEC,
        TCP_NODELAY,
        TCP_QUICKACK,
        TCP_MAXSEG,
        TCP_FASTOPEN,
        TCP_USER_TIMEOUT,
        TCP_CONGESTION,
        TCP_DEFER_ACCEPT,
        TCP_INFO,
        TCP_WINDOW_CLAMP,
        TCP_SYNCNT,
        TCP_KEEPIDLE,
        TCP_KEEPINTVL,
        TCP_KEEPCNT,
        TCP_CORK,
        IP_TTL,
        IP_TOS,
        IPV6_V6ONLY,
        MSG_PEEK,
        MSG_OOB,
        MSG_DONTWAIT,
        MSG_WAITALL,
        MSG_MORE,
        MSG_NOSIGNAL,
        MSG_TRUNC,
        MSG_CTRUNC,
        MSG_CMSG_CLOEXEC,
        MSG_EOR,
        MSG_DONTROUTE,
        MSG_CONFIRM,
        IP_PKTINFO,
        IP_HDRINCL,
        IP_OPTIONS,
        IP_RECVTTL,
        IP_RECVTOS,
        IP_RECVERR,
        IP_MULTICAST_IF,
        IP_MULTICAST_TTL,
        IP_MULTICAST_LOOP,
        IP_ADD_MEMBERSHIP,
        IP_DROP_MEMBERSHIP,
        IPV6_UNICAST_HOPS,
        IPV6_MULTICAST_HOPS,
        IPV6_MULTICAST_IF,
        IPV6_MULTICAST_LOOP,
        IPV6_TCLASS,
        IPV6_RECVPKTINFO,
        IPV6_PKTINFO,
        IPV6_RECVHOPLIMIT,
        IPV6_HOPLIMIT,
        IPV6_RECVTCLASS,
        IPV6_RECVHOPOPTS,
        IPV6_RTHDR,
        IPV6_NEXTHOP,
        IPV6_RECVRTHDR,
        IPV6_RECVDSTOPTS,
        IPV6_DSTOPTS,
        IPV6_HOPOPTS,
        SHUT_RD,
        SHUT_WR,
        SHUT_RDWR,
        SOMAXCONN,
        INADDR_ANY,
        INADDR_LOOPBACK,
        INADDR_BROADCAST,
        AI_ADDRCONFIG,
        AI_ALL,
        AI_CANONNAME,
        AI_NUMERICHOST,
        AI_NUMERICSERV,
        AI_PASSIVE,
        AI_V4MAPPED,
        NI_DGRAM,
        NI_NAMEREQD,
        NI_NOFQDN,
        NI_NUMERICHOST,
        NI_NUMERICSERV,
        EAI_AGAIN,
        EAI_BADFLAGS,
        EAI_FAIL,
        EAI_FAMILY,
        EAI_MEMORY,
        EAI_NONAME,
        EAI_SERVICE,
        EAI_SOCKTYPE,
        EAI_SYSTEM,
        EAI_NODATA,
        EAI_OVERFLOW,
        INADDR_NONE,
        IPPROTO_EGP,
        IPPROTO_IDP,
        IPPROTO_PIM,
        IPPROTO_PUP,
        IPPROTO_RSVP,
        IPPROTO_TP,
        IPV6_CHECKSUM,
        IPV6_DONTFRAG,
        IPV6_HDRINCL,
        IPV6_PATHMTU,
        IPV6_RECVERR,
        IPV6_RECVPATHMTU,
        IPV6_RTHDRDSTOPTS,
        IP_ADD_SOURCE_MEMBERSHIP,
        IP_BIND_ADDRESS_NO_PORT,
        IP_BLOCK_SOURCE,
        IP_DEFAULT_MULTICAST_LOOP,
        IP_DEFAULT_MULTICAST_TTL,
        IP_DROP_SOURCE_MEMBERSHIP,
        IP_FREEBIND,
        IP_RECVOPTS,
        IP_RECVORIGDSTADDR,
        IP_RETOPTS,
        IP_TRANSPARENT,
        IP_UNBLOCK_SOURCE,
        MSG_ERRQUEUE,
        MSG_FASTOPEN,
        NI_IDN,
        NI_MAXHOST,
        SO_BINDTOIFINDEX,
        SO_DEBUG,
        SO_INCOMING_CPU,
        SO_ORIGINAL_DST,
        TCP_CC_INFO,
        TCP_FASTOPEN_CONNECT,
        TCP_FASTOPEN_KEY,
        TCP_FASTOPEN_NO_COOKIE,
        TCP_INQ,
        TCP_LINGER2,
        TCP_MD5SIG,
        TCP_MD5SIG_EXT,
        TCP_NOTSENT_LOWAT,
        TCP_QUEUE_SEQ,
        TCP_REPAIR,
        TCP_REPAIR_OPTIONS,
        TCP_REPAIR_QUEUE,
        TCP_REPAIR_WINDOW,
        TCP_SAVED_SYN,
        TCP_SAVE_SYN,
        TCP_THIN_DUPACK,
        TCP_THIN_LINEAR_TIMEOUTS,
        TCP_TIMESTAMP,
        TCP_ULP,
        TCP_ZEROCOPY_RECEIVE
    );
}

fn num(n: impl Into<i64>) -> V {
    V::int(n.into())
}
fn number(n: &V) -> Py<i32> {
    i32::try_from(n.storage().as_i64()?).map_err(|_| overflow("integer out of range"))
}
fn fd_error(code: i32) -> V {
    os_error(io::Error::from_raw_os_error(code))
}
fn options(sock: &SockRef<'_>, n: &str, args: &[V]) -> Py {
    let fd = sock.as_raw_fd();
    let level = number(&args[1])?;
    let key = number(&args[2])?;
    if n == "getsockopt" {
        let len = number(&args[3])?;
        if !(0..=1024).contains(&len) {
            return Err(os_error(io::Error::from_raw_os_error(libc::EINVAL)));
        }
        let mut data = [0u8; 1024];
        let mut size = if len == 0 { 4 } else { len as libc::socklen_t };
        // SAFETY: the buffer covers the requested length and is zeroed,
        // including for short integer-valued options.
        if unsafe { libc::getsockopt(fd, level, key, data.as_mut_ptr().cast(), &mut size) } < 0 {
            return Err(os_error(io::Error::last_os_error()));
        }
        if len == 0 {
            return Ok(num(i32::from_ne_bytes(data[..4].try_into().unwrap())));
        }
        return Ok(V::bytes(data[..(size as usize).min(data.len())].to_vec()));
    }
    if args[3].is_none() {
        let len = args
            .get(4)
            .ok_or_else(|| ty("missing socket option length"))?
            .as_i64()?;
        let len = u32::try_from(len).map_err(|_| overflow("socket option length out of range"))?;
        // SAFETY: this form explicitly passes NULL. The kernel validates the
        // length according to the option and never reads a user buffer.
        if unsafe { libc::setsockopt(fd, level, key, std::ptr::null(), len) } < 0 {
            return Err(os_error(io::Error::last_os_error()));
        }
        return ok();
    }
    let data = if args[3].is_buffer() {
        methods::binary::bytes_data(&args[3])?
    } else {
        number(&args[3])?.to_ne_bytes().to_vec()
    };
    let len = u32::try_from(data.len()).map_err(|_| overflow("socket option too long"))?;
    // SAFETY: data is live and initialized through the stated byte length.
    if unsafe { libc::setsockopt(fd, level, key, data.as_ptr().cast(), len) } < 0 {
        return Err(os_error(io::Error::last_os_error()));
    }
    ok()
}

impl Vm {
    fn register_socket(&mut self, s: Socket) -> V {
        num(self.remember_file(File::from(OwnedFd::from(s))))
    }
    pub(super) fn socket_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        let count = match n {
            "if_nameindex" => 0,
            "if_nametoindex" | "if_indextoname" | "inet_aton" | "getprotobyname" | "accept"
            | "getsockname" | "getpeername" => 1,
            "open" | "pair" | "recv" | "recvfrom" | "send" => 3,
            "sendto" | "getsockopt" | "setsockopt" | "recvmsg" => 4,
            "sendmsg" => 5,
            "getaddrinfo" | "start_addrinfo" => 6,
            "start_file_read" => 3,
            "finish_io" | "cancel_io" => 1,
            _ => 2,
        };
        arity(n, args, count, if n == "setsockopt" { 5 } else { count })?;
        match n {
            "open" | "pair" => {
                let family = number(&args[0])?;
                let typ = number(&args[1])?;
                let proto = number(&args[2])?;
                if !matches!(family, libc::AF_INET | libc::AF_INET6 | libc::AF_UNIX) {
                    return Err(fd_error(libc::EAFNOSUPPORT));
                }
                if !matches!(
                    typ & !(libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC),
                    libc::SOCK_STREAM | libc::SOCK_DGRAM | libc::SOCK_SEQPACKET
                ) {
                    return Err(fd_error(libc::ESOCKTNOSUPPORT));
                }
                let protocol = if proto == 0 { None } else { Some(proto.into()) };
                if n == "pair" {
                    let (a, b) =
                        Socket::pair(family.into(), typ.into(), protocol).map_err(os_error)?;
                    return Ok(V::tuple(vec![
                        self.register_socket(a),
                        self.register_socket(b),
                    ]));
                }
                let s = Socket::new(family.into(), typ.into(), protocol).map_err(os_error)?;
                return Ok(self.register_socket(s));
            }
            "sendmsg" => return self.send_message(args),
            "recvmsg" => return self.receive_message(args),
            "getaddrinfo" | "getnameinfo" => {
                let result = address::reply(address::Query::new(self, args)?.run())?;
                if n == "getnameinfo" {
                    let module = self.import("_socket")?;
                    return self.call_method(&module, "_resolved", &[result]);
                }
                return Ok(result);
            }
            "start_addrinfo" | "start_nameinfo" => return self.start_lookup(args),
            "start_file_read" => return self.start_file_read(args),
            "finish_io" | "cancel_io" => return self.finish_io(&args[0], n == "cancel_io"),
            "getservbyname" | "getservbyport" | "getprotobyname" | "if_nameindex"
            | "if_nametoindex" | "if_indextoname" => return lookup::lookup(n, args),
            "inet_ntop" | "inet_pton" | "inet_aton" => return address::inet(n, args),
            _ => {}
        }
        let addr = match n {
            "bind" | "connect" => Some(address::from_value(self, &args[1])?),
            "sendto" => Some(address::from_value(self, &args[3])?),
            _ => None,
        };
        let fd = number(&args[0])?;
        let h = self.file_handle(fd)?;
        match n {
            "accept" => {
                let (new, peer) = self.descriptor_io(&h, |file| SockRef::from(&*file).accept())?;
                return Ok(V::tuple(vec![
                    self.register_socket(new),
                    address::to_value(&peer),
                ]));
            }
            "send" | "sendto" => {
                let data = methods::binary::bytes_data(&args[1])?;
                let flags = number(&args[2])? | libc::MSG_NOSIGNAL;
                let count = self.descriptor_io(&h, |file| {
                    let sock = SockRef::from(&*file);
                    if let Some(a) = &addr {
                        sock.send_to_with_flags(&data, a, flags)
                    } else {
                        sock.send_with_flags(&data, flags)
                    }
                })?;
                return Ok(num(count as i64));
            }
            "recv" | "recvfrom" => {
                let size = usize::try_from(args[1].as_i64()?)
                    .map_err(|_| value_error("negative buffersize in recv"))?;
                let flags = number(&args[2])?;
                let mut data = Vec::<u8>::new();
                data.py_reserve_exact(size)
                    .map_err(|_| err("MemoryError", "buffer is too large"))?;
                let buffer = &mut data.spare_capacity_mut()[..size];
                // Some combinations of socket type and MSG_TRUNC discard the
                // payload without filling the returned number of bytes.
                if flags & libc::MSG_TRUNC != 0 {
                    buffer.fill(std::mem::MaybeUninit::new(0));
                }
                let (len, peer) = self.descriptor_io(&h, |file| {
                    let sock = SockRef::from(&*file);
                    if n == "recv" {
                        sock.recv_with_flags(buffer, flags).map(|len| (len, None))
                    } else {
                        sock.recv_from_with_flags(buffer, flags)
                            .map(|(len, peer)| (len, Some(peer)))
                    }
                })?;
                // SAFETY: recv initializes the prefix it returns, capped by
                // capacity because Linux MSG_TRUNC can return a larger length.
                unsafe {
                    data.set_len(len.min(size));
                }
                let bytes = V::bytes(data);
                return Ok(if let Some(p) = peer {
                    V::tuple(vec![bytes, address::to_value(&p)])
                } else {
                    bytes
                });
            }
            _ => {}
        }
        let guard = h.borrow();
        let file = guard.as_ref().ok_or_else(|| fd_error(libc::EBADF))?;
        let sock = SockRef::from(file);
        match n {
            "bind" => sock.bind(&addr.unwrap()).map_err(os_error)?,
            "connect" => sock.connect(&addr.unwrap()).map_err(os_error)?,
            "listen" => sock.listen(number(&args[1])?.max(0)).map_err(os_error)?,
            "shutdown" => {
                let how = match number(&args[1])? {
                    libc::SHUT_RD => Shutdown::Read,
                    libc::SHUT_WR => Shutdown::Write,
                    libc::SHUT_RDWR => Shutdown::Both,
                    _ => return Err(fd_error(libc::EINVAL)),
                };
                sock.shutdown(how).map_err(os_error)?;
            }
            "getsockname" => return Ok(address::to_value(&sock.local_addr().map_err(os_error)?)),
            "getpeername" => return Ok(address::to_value(&sock.peer_addr().map_err(os_error)?)),
            "setsockopt" | "getsockopt" => return options(&sock, n, args),
            _ => return Err(unsupported(format!("socket operation {n}"))),
        }
        ok()
    }
}
