//! UUID v1 keeps time monotonic per process. Concurrent PyAOT processes can
//! reserve separate sequences, but other providers and later boots cannot
//! participate. Always report SafeUUID.unsafe.
use super::*;
use std::os::{
    linux::net::SocketAddrExt,
    unix::net::{SocketAddr, UnixDatagram},
};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default)]
pub(crate) struct Clock {
    node: Option<[u8; 6]>,
    pid: u32,
    last: u64,
    seq: u16,
    previous_tick: u64,
    reservation: Option<UnixDatagram>,
}

impl Clock {
    pub(crate) fn after_fork(&mut self) {
        self.reservation = None;
        self.pid = 0;
    }

    fn reserve(&mut self, start: u16) {
        // An abstract address is an atomic, process-lifetime claim on a
        // 14-bit clock sequence in this Linux network namespace. It needs
        // neither a persistent state file nor a service. No data is sent.
        // If sockets are forbidden, retain the ordinary random sequence.
        self.seq = start & 0x3fff;
        self.reservation = None;
        for offset in 0..64 {
            let seq = (self.seq + offset) & 0x3fff;
            let name = format!("pyaot.uuid1.{seq:04x}");
            let Ok(addr) = SocketAddr::from_abstract_name(name) else {
                break;
            };
            match UnixDatagram::bind_addr(&addr) {
                Ok(socket) => {
                    self.reservation = Some(socket);
                    self.seq = seq;
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => continue,
                Err(_) => break,
            }
        }
    }

    fn next(&mut self, ticks: u64) -> u64 {
        // Compare observed wall times, not the synthesized timestamp used
        // to distinguish multiple UUIDs within one 100-nanosecond tick.
        if ticks < self.previous_tick {
            self.reserve(self.seq + 1)
        }
        self.previous_tick = ticks;
        self.last = ticks.max(self.last + 1);
        self.last
    }
}

fn interface_address() -> Option<[u8; 6]> {
    let mut first = std::ptr::null_mut();
    // SAFETY: on success getifaddrs returns an owned list with one sockaddr
    // per non-null address, kept alive until the matching freeifaddrs below.
    if unsafe { libc::getifaddrs(&mut first) } != 0 {
        return None;
    }
    let mut cursor = first;
    let mut selected = None;
    while !cursor.is_null() {
        // SAFETY: the list is unchanged and this entry is not null.
        let interface = unsafe { &*cursor };
        cursor = interface.ifa_next;
        let addr = interface.ifa_addr;
        if addr.is_null() || interface.ifa_flags & libc::IFF_LOOPBACK as u32 != 0 {
            continue;
        }
        // SAFETY: Linux supplies sockaddr_ll for AF_PACKET addresses.
        if unsafe { (*addr).sa_family } as i32 != libc::AF_PACKET {
            continue;
        }
        let link = unsafe { &*addr.cast::<libc::sockaddr_ll>() };
        if link.sll_halen != 6 {
            continue;
        }
        let mut bytes = [0u8; 6];
        bytes.copy_from_slice(&link.sll_addr[..6]);
        if bytes == [0; 6] || bytes[0] & 1 != 0 {
            continue;
        }
        selected = Some(bytes);
        if bytes[0] & 2 == 0 {
            break;
        }
    }
    // SAFETY: no reference to the list is used after this point.
    unsafe { libc::freeifaddrs(first) };
    selected
}

pub fn init(vm: &mut Vm, attrs: &V) {
    if vm.uuid_clock.node.is_none() {
        vm.uuid_clock.node = interface_address();
    }
    attrs.put(
        "has_stable_extractable_node",
        V::bool(vm.uuid_clock.node.is_some()),
    );
    attrs.put("has_uuid_generate_time_safe", V::int(1));
    export(attrs, "_uuid", "generate_time_safe");
}

pub fn generate(vm: &mut Vm, args: &[V], kw: &Kw) -> Py {
    no_kw("generate_time_safe", kw)?;
    arity("generate_time_safe", args, 0, 0)?;
    let pid = std::process::id();
    if vm.uuid_clock.pid != pid {
        let random = vm.os_builtin("os.urandom", &[V::int(8)], &Kw::new())?;
        let bytes = methods::binary::bytes_data(&random)?;
        let clock = &mut vm.uuid_clock;
        clock.pid = pid;
        clock.reserve(u16::from_be_bytes([bytes[0], bytes[1]]));
        if clock.node.is_none() {
            let mut node = [0u8; 6];
            node.copy_from_slice(&bytes[2..8]);
            node[0] |= 1;
            clock.node = Some(node);
        }
    }
    let clock = &mut vm.uuid_clock;
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| value_error("system clock predates Unix epoch"))?;
    let ticks = (elapsed.as_nanos() / 100) as u64 + 0x01b2_1dd2_1381_4000;
    let time = clock.next(ticks);
    let mut out = Vec::with_capacity(16);
    out.extend((time as u32).to_be_bytes());
    out.extend(((time >> 32) as u16).to_be_bytes());
    out.extend((((time >> 48) as u16 & 0x0fff) | 0x1000).to_be_bytes());
    out.extend((clock.seq | 0x8000).to_be_bytes());
    out.extend(clock.node.expect("node initialized with process clock"));
    Ok(V::tuple(vec![V::bytes(out), V::int(-1)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simultaneous_equal_seeds_and_clock_rollback() {
        let mut first = Clock::default();
        let mut second = Clock::default();
        first.reserve(0x3fff);
        second.reserve(0x3fff);
        assert!(first.reservation.is_some() && second.reservation.is_some());
        assert_ne!(first.seq, second.seq);
        let before = first.seq;
        assert_eq!(first.next(123), 123);
        assert_eq!(first.next(123), 124);
        assert_eq!(first.next(123), 125);
        assert_eq!(first.seq, before);
        assert_eq!(first.next(90), 126);
        assert_ne!(first.seq, before);
        assert_ne!(first.seq, second.seq);
        first.after_fork();
        assert!(first.reservation.is_none());
    }
}
