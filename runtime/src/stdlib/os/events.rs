//! Linux pollable counters and clocks share the regular descriptor table.
use super::*;
use std::{fs::File, io, mem::MaybeUninit, os::fd::FromRawFd};

pub(super) const NAMES: &str = "eventfd eventfd_read eventfd_write timerfd_create timerfd_gettime timerfd_gettime_ns timerfd_settime timerfd_settime_ns";

pub(super) fn init(attrs: &V) {
    export(attrs, "os", NAMES);
    macro_rules! flags{($($name:ident),*)=>{$(attrs.put(stringify!($name),V::int(libc::$name.into()));)*}}
    flags!(
        EFD_CLOEXEC,
        EFD_SEMAPHORE,
        EFD_NONBLOCK,
        TFD_NONBLOCK,
        TFD_CLOEXEC,
        TFD_TIMER_ABSTIME,
        TFD_TIMER_CANCEL_ON_SET
    );
}

fn time_value(t: libc::timespec, nano: bool) -> V {
    if nano {
        V::big(BigInt::from(t.tv_sec) * 1_000_000_000 + t.tv_nsec)
    } else {
        V::float(t.tv_sec as f64 + t.tv_nsec as f64 / 1e9)
    }
}

fn timeout(vm: &mut Vm, obj: Option<&V>, nano: bool) -> Py<libc::timespec> {
    let ns = match obj {
        None => 0,
        Some(v) if nano => vm.index(v)?,
        Some(v) => {
            let ns = (vm.real(v)? * 1e9).floor();
            if ns.is_nan() {
                return Err(value_error("Invalid value NaN (not a number)"));
            }
            if ns < i64::MIN as f64 || ns >= -(i64::MIN as f64) {
                return Err(overflow("timestamp out of range"));
            }
            ns as i64
        }
    };
    Ok(libc::timespec {
        tv_sec: ns.div_euclid(1_000_000_000),
        tv_nsec: ns.rem_euclid(1_000_000_000),
    })
}

fn flags(vm: &mut Vm, v: Option<&V>, default: i32) -> Py<i32> {
    let Some(v) = v else { return Ok(default) };
    i32::try_from(vm.index(v)?).map_err(|_| overflow("flags out of range"))
}

impl Vm {
    fn own_event_fd(&mut self, fd: i32) -> Py {
        if fd < 0 {
            return Err(os_error(io::Error::last_os_error()));
        }
        // SAFETY: the descriptor was just created and has no other owner.
        Ok(V::int(
            self.remember_file(unsafe { File::from_raw_fd(fd) }).into(),
        ))
    }

    pub(super) fn event_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        match n {
            "eventfd" => {
                let [init, bits] = named(n, args, kw, ["initval", "flags"], 1)?;
                let init = u32::try_from(self.index(init.unwrap())?)
                    .map_err(|_| overflow("initval out of range"))?;
                let bits = flags(self, bits, libc::EFD_CLOEXEC)?;
                // SAFETY: eventfd takes only scalar input.
                self.own_event_fd(unsafe { libc::eventfd(init, bits) })
            }
            "eventfd_write" | "eventfd_read" => {
                let (fd, value) = if n == "eventfd_write" {
                    let [fd, v] = named(n, args, kw, ["fd", "value"], 2)?;
                    (fd, v)
                } else {
                    let [fd] = named(n, args, kw, ["fd"], 1)?;
                    (fd, None)
                };
                let id = self.fildes(fd.unwrap())?;
                let mut number = if let Some(v) = value {
                    self.index_integer(v)?
                        .to_u64()
                        .ok_or_else(|| overflow("value out of range for unsigned long long"))?
                } else {
                    0
                };
                let fd = self.raw_descriptor(id)?;
                // SAFETY: eventfd counters are native-endian, eight-byte words.
                let count = unsafe {
                    if value.is_some() {
                        libc::write(fd, (&raw const number).cast(), 8)
                    } else {
                        libc::read(fd, (&raw mut number).cast(), 8)
                    }
                };
                if count < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                if count != 8 {
                    return Err(os_error(io::Error::from_raw_os_error(libc::EIO)));
                }
                if value.is_some() {
                    ok()
                } else {
                    Ok(V::big(number.into()))
                }
            }
            "timerfd_create" => {
                arity(n, args, 1, 1)?;
                keywords(n, kw, &["flags"])?;
                let clock = i32::try_from(self.index(&args[0])?)
                    .map_err(|_| overflow("clockid out of range"))?;
                let bits = flags(self, kw.get("flags"), 0)? | libc::TFD_CLOEXEC;
                // SAFETY: the clock ID and flags are scalar inputs.
                self.own_event_fd(unsafe { libc::timerfd_create(clock, bits) })
            }
            _ => {
                arity(n, args, 1, 1)?;
                let id = self.fildes(&args[0])?;
                let nano = n.ends_with("_ns");
                let mut output = MaybeUninit::<libc::itimerspec>::uninit();
                let rc = if n.starts_with("timerfd_set") {
                    keywords(n, kw, &["flags", "initial", "interval"])?;
                    let bits = flags(self, kw.get("flags"), 0)?;
                    let spec = libc::itimerspec {
                        it_value: timeout(self, kw.get("initial"), nano)?,
                        it_interval: timeout(self, kw.get("interval"), nano)?,
                    };
                    let fd = self.raw_descriptor(id)?;
                    // SAFETY: the input is initialized and output is disjoint.
                    unsafe { libc::timerfd_settime(fd, bits, &spec, output.as_mut_ptr()) }
                } else {
                    no_kw(n, kw)?;
                    let fd = self.raw_descriptor(id)?;
                    unsafe { libc::timerfd_gettime(fd, output.as_mut_ptr()) }
                };
                if rc < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                // SAFETY: both successful syscalls fully initialize output.
                let t = unsafe { output.assume_init() };
                Ok(V::tuple(vec![
                    time_value(t.it_value, nano),
                    time_value(t.it_interval, nano),
                ]))
            }
        }
    }
}
