//! POSIX signal sets, synchronous waits, and interval timers.
use super::*;
use std::ffi::CStr;

pub(crate) fn send_pidfd(fd: i32, signal: i32, flags: i32) -> Py<()> {
    // SAFETY: the kernel validates the managed pidfd. No user
    // pointer is accepted as siginfo.
    if unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            fd,
            signal,
            ptr::null::<libc::siginfo_t>(),
            flags,
        )
    } < 0
    {
        return Err(os_error(io::Error::last_os_error()));
    }
    Ok(())
}

fn numbers(set: &libc::sigset_t) -> V {
    let mut result = vec![];
    for n in 1..=libc::SIGRTMAX() {
        // SAFETY: set is initialized and the signal is in range.
        if unsafe { libc::sigismember(set, n) } == 1 {
            result.push(V::int(n.into()))
        }
    }
    V::list(result)
}
fn duration(t: libc::timeval) -> V {
    V::float(t.tv_sec as f64 + t.tv_usec as f64 / 1e6)
}
fn limit(value: f64) -> Py<libc::timeval> {
    if value.is_nan() {
        return Err(value_error("Invalid value NaN"));
    }
    let micros = (value * 1e6)
        .ceil()
        .to_i64()
        .ok_or_else(|| overflow("timestamp out of range"))?;
    Ok(libc::timeval {
        tv_sec: micros.div_euclid(1_000_000),
        tv_usec: micros.rem_euclid(1_000_000),
    })
}

impl Vm {
    pub(crate) fn make_sigset(&mut self, iter: &V) -> Py<libc::sigset_t> {
        let mut set = empty();
        for value in self.collect_iter(iter)? {
            let number = self
                .index_integer(&value)?
                .to_i32()
                .filter(|n| (1..=libc::SIGRTMAX()).contains(n))
                .ok_or_else(|| value_error("signal number out of range"))?;
            // SAFETY: glibc reserves signals 32 and 33 for its threading library.
            if unsafe { libc::sigaddset(&mut set, number) } != 0 {
                self.warn(
                    "RuntimeWarning",
                    &format!("invalid signal number {number}, please use valid_signals()"),
                    1,
                )?;
            }
        }
        Ok(set)
    }
    fn timer_operation(&mut self, name: &str, args: &[V]) -> Py {
        let set = name == "setitimer";
        if set {
            arity(name, args, 2, 3)?;
        } else {
            arity(name, args, 1, 1)?;
        }
        let which = self.process_int(&args[0])? as _;
        let mut disarming = false;
        // SAFETY: itimerval consists entirely of timeval integer fields.
        let mut result: libc::itimerval = unsafe { std::mem::zeroed() };
        let rc = if set {
            let time = libc::itimerval {
                it_value: limit(self.real(&args[1])?)?,
                it_interval: limit(
                    args.get(2)
                        .map(|v| self.real(v))
                        .transpose()?
                        .unwrap_or_default(),
                )?,
            };
            disarming = time.it_value.tv_sec == 0 && time.it_value.tv_usec == 0;
            // SAFETY: the kernel copies the new timer and fills the old value.
            unsafe { libc::setitimer(which, &time, &mut result) }
        } else {
            unsafe { libc::getitimer(which, &mut result) }
        };
        if rc < 0 {
            let e = io::Error::last_os_error();
            let number = e.raw_os_error().unwrap_or(libc::EINVAL);
            let text = e.to_string();
            let message = text.split(" (os error ").next().unwrap_or(&text);
            let cls = self.classes["ItimerError"].clone();
            return Err(self.call(&cls, &[V::int(number.into()), V::str(message)], &Kw::new())?);
        }
        // The interval can tick again between entering its callback and
        // disarming it. Coalesce only that timer's pending kernel tick.
        // Explicit raises and other timers must remain deliverable.
        if set {
            let signum = match which {
                libc::ITIMER_REAL => libc::SIGALRM,
                libc::ITIMER_VIRTUAL => libc::SIGVTALRM,
                libc::ITIMER_PROF => libc::SIGPROF,
                _ => 0,
            };
            let was_periodic = result.it_interval.tv_sec != 0 || result.it_interval.tv_usec != 0;
            self.signals.finish_timer(signum, disarming && was_periodic);
        }
        Ok(V::tuple(vec![
            duration(result.it_value),
            duration(result.it_interval),
        ]))
    }
    fn wait_for_signal(&mut self, name: &str, args: &[V]) -> Py {
        let timed = name == "sigtimedwait";
        let count = if timed { 2 } else { 1 };
        arity(name, args, count, count)?;
        let set = self.make_sigset(&args[0])?;
        let deadline = if timed {
            let seconds = self.real(&args[1])?;
            if seconds < 0.0 {
                return Err(value_error("timeout must be non-negative"));
            }
            if seconds.is_nan() {
                return Err(value_error("Invalid value NaN"));
            }
            let d = Duration::try_from_secs_f64(seconds)
                .map_err(|_| overflow("timestamp out of range"))?;
            Some(
                Instant::now()
                    .checked_add(d)
                    .ok_or_else(|| overflow("timestamp out of range"))?,
            )
        } else {
            None
        };
        // SAFETY: a zero-filled siginfo_t is valid even if a field is unused.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        loop {
            let remaining = deadline.map(|t| t.saturating_duration_since(Instant::now()));
            let timeout = remaining.map(|d| libc::timespec {
                tv_sec: d.as_secs() as i64,
                tv_nsec: i64::from(d.subsec_nanos()),
            });
            // SAFETY: input masks, timespec and output record are all live.
            let n = unsafe {
                libc::sigtimedwait(
                    &set,
                    &mut info,
                    timeout.as_ref().map_or(ptr::null(), ptr::from_ref),
                )
            };
            if n >= 0 {
                if name == "sigwait" {
                    return Ok(V::int(n.into()));
                }
                // SAFETY: on both supported Linux LP64 targets si_band is
                // the long at the start of the union after the 16-byte header.
                let (pid, uid, status, band) = unsafe {
                    (
                        info.si_pid(),
                        info.si_uid(),
                        info.si_status(),
                        ptr::from_ref(&info).cast::<i64>().add(2).read_unaligned(),
                    )
                };
                let cls = self.classes["struct_siginfo"].clone();
                return self.call1(
                    &cls,
                    &V::tuple(
                        [
                            i64::from(info.si_signo),
                            info.si_code.into(),
                            info.si_errno.into(),
                            pid.into(),
                            uid.into(),
                            status.into(),
                            band,
                        ]
                        .map(V::int)
                        .to_vec(),
                    ),
                );
            }
            let e = io::Error::last_os_error();
            if timed && e.raw_os_error() == Some(libc::EAGAIN) {
                return ok();
            }
            if e.kind() != io::ErrorKind::Interrupted {
                return Err(os_error(e));
            }
            self.check_signals()?;
        }
    }

    pub(super) fn posix_signal(&mut self, name: &str, args: &[V]) -> Py {
        match name {
            "valid_signals" => {
                arity(name, args, 0, 0)?;
                let set = V::set(false);
                for n in (1..=31).chain(libc::SIGRTMIN()..=libc::SIGRTMAX()) {
                    self.put_item(&set, &V::int(n.into()), &V::NONE)?;
                }
                Ok(set)
            }
            "strsignal" => {
                arity(name, args, 1, 1)?;
                let n = self.signum(&args[0])?;
                // SAFETY: copy libc's borrowed string before any user code runs.
                let ptr = unsafe { libc::strsignal(n) };
                if ptr.is_null() {
                    return ok();
                }
                Ok(V::str(unsafe { CStr::from_ptr(ptr) }.to_string_lossy()))
            }
            "alarm" => {
                arity(name, args, 1, 1)?;
                let seconds = self.process_int(&args[0])?;
                // SAFETY: alarm accepts a scalar number of seconds.
                let previous = unsafe { libc::alarm(seconds as u32) };
                self.signals.finish_timer(libc::SIGALRM, seconds == 0);
                Ok(V::int(previous.into()))
            }
            "pause" => {
                arity(name, args, 0, 0)?;
                if let Err(e) = poll(&mut [], None)
                    && e.kind() != io::ErrorKind::Interrupted
                {
                    return Err(os_error(e));
                }
                self.check_signals()?;
                ok()
            }
            "getitimer" | "setitimer" => self.timer_operation(name, args),
            "sigpending" => {
                arity(name, args, 0, 0)?;
                let mut set = empty();
                // SAFETY: sigpending writes into a valid sigset_t.
                if unsafe { libc::sigpending(&mut set) } < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                Ok(numbers(&set))
            }
            "pthread_sigmask" => {
                arity(name, args, 2, 2)?;
                let how = self.process_int(&args[0])?;
                let new = self.make_sigset(&args[1])?;
                let mut old = empty();
                // SAFETY: the old and new masks are disjoint.
                let code = unsafe { libc::pthread_sigmask(how, &new, &mut old) };
                if code != 0 {
                    return Err(os_error(io::Error::from_raw_os_error(code)));
                }
                self.check_signals()?;
                Ok(numbers(&old))
            }
            "sigwait" | "sigwaitinfo" | "sigtimedwait" => self.wait_for_signal(name, args),
            "pidfd_send_signal" => {
                arity(name, args, 2, 4)?;
                let fd = self.fd_from(&args[0])?;
                let signal = self.process_int(&args[1])?;
                if args.get(2).is_some_and(|v| !v.is_none()) {
                    return Err(ty("siginfo must be None"));
                }
                let flags = args
                    .get(3)
                    .map(|v| self.process_int(v))
                    .transpose()?
                    .unwrap_or_default();
                let fd = self.raw_descriptor(fd)?;
                send_pidfd(fd, signal, flags)?;
                self.check_signals()?;
                ok()
            }
            _ => Err(ty("unknown signal operation")),
        }
    }
}
