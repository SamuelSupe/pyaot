//! Linux signal delivery. Only the main thread runs managed callbacks.
//! Signal handlers communicate only
//! through lock-free atomics and a non-blocking write, never through Rust
//! objects or the interpreter stack.
use super::*;
use std::{
    io,
    os::fd::{AsFd, AsRawFd, OwnedFd},
    ptr,
    sync::atomic::{AtomicI32, AtomicU8, AtomicU64, Ordering as Order},
    time::{Duration, Instant},
};
pub mod dump;
mod posix;
pub(crate) use posix::send_pidfd;

#[allow(non_upper_case_globals)]
#[unsafe(no_mangle)]
pub static pyaot_pending_signals: AtomicU64 = AtomicU64::new(0);
static WAKEUP: AtomicI32 = AtomicI32::new(-1);
static WRITE_ERROR: AtomicI32 = AtomicI32::new(0);

#[derive(Default)]
pub struct Signals {
    pub dumps: dump::Dumps,
    handlers: HashMap<i32, V>,
    wakeup: Option<(i32, OwnedFd)>,
    warn_full: bool,
    handling_timers: u64,
}
impl Drop for Signals {
    fn drop(&mut self) {
        WAKEUP.store(-1, Order::Release);
    }
}

pub fn pending() -> bool {
    pyaot_pending_signals.load(Order::Acquire) != 0
}

// SIGALRM, SIGVTALRM and SIGPROF can also be sent explicitly. Keep both
// sources when the OS coalesces their notifications into one pending bit.
const TICK: u8 = 1;
const EXPLICIT: u8 = 2;
static REAL: AtomicU8 = AtomicU8::new(0);
static VIRTUAL: AtomicU8 = AtomicU8::new(0);
static PROFILING: AtomicU8 = AtomicU8::new(0);

fn timer_events(signum: i32) -> Option<&'static AtomicU8> {
    match signum {
        libc::SIGALRM => Some(&REAL),
        libc::SIGVTALRM => Some(&VIRTUAL),
        libc::SIGPROF => Some(&PROFILING),
        _ => None,
    }
}

impl Signals {
    // A tick arriving during its callback remains queued. Once the callback
    // returns (even on error), publish that tick without writing a second
    // wakeup byte. A replacement timer starts an independent interval.
    fn finish_timer(&mut self, signum: i32, cancel: bool) {
        let Some(events) = timer_events(signum) else {
            return;
        };
        let bit = 1u64 << (signum - 1);
        if self.handling_timers & bit == 0 {
            return;
        }
        self.handling_timers &= !bit;
        if cancel {
            events.fetch_and(!TICK, Order::AcqRel);
        }
        if events.load(Order::Acquire) != 0 {
            pyaot_pending_signals.fetch_or(bit, Order::Release);
        }
    }
}

extern "C" fn record(signum: libc::c_int, info: *mut libc::siginfo_t, _: *mut libc::c_void) {
    // SAFETY: installed with SA_SIGINFO. Linux supplies siginfo for the
    // duration of the call. Only the fixed header field is inspected.
    let source = if !info.is_null() && unsafe { (*info).si_code == libc::SI_KERNEL } {
        TICK
    } else {
        EXPLICIT
    };
    enqueue(signum, source);
}

fn enqueue(signum: i32, source: u8) {
    if !(1..=64).contains(&signum) {
        return;
    }
    if let Some(events) = timer_events(signum) {
        events.fetch_or(source, Order::Release);
    }
    pyaot_pending_signals.fetch_or(1u64 << (signum - 1), Order::Release);
    let fd = WAKEUP.load(Order::Acquire);
    if fd >= 0 {
        // SAFETY: write is async-signal-safe. Save errno even on EAGAIN.
        unsafe {
            let errno = libc::__errno_location();
            let old = *errno;
            let value = signum as u8;
            if libc::write(fd, (&raw const value).cast(), 1) < 0 {
                WRITE_ERROR.store(*errno, Order::Release);
            }
            *errno = old;
        }
    }
}

fn empty() -> libc::sigset_t {
    // SAFETY: sigset_t is a bit set. sigemptyset initializes all usable bits.
    unsafe {
        let mut set = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        set
    }
}

pub fn block_for_launcher() -> libc::sigset_t {
    let mut old = empty();
    let mut all = empty();
    // SAFETY: both masks live through the calls. SIGKILL, SIGSTOP and
    // internal threading signals are automatically ignored by sigmask.
    unsafe {
        libc::sigfillset(&mut all);
        for signal in [
            libc::SIGSEGV,
            libc::SIGBUS,
            libc::SIGILL,
            libc::SIGFPE,
            libc::SIGTRAP,
            libc::SIGABRT,
            libc::SIGSYS,
        ] {
            libc::sigdelset(&mut all, signal);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &all, &mut old);
    }
    old
}

pub fn start_main() {
    if handler(libc::SIGINT).is_ok_and(|h| h.sa_sigaction == libc::SIG_DFL) {
        let _ = install(libc::SIGINT, record as *const () as usize);
    }
}

pub fn after_fork() {
    for events in [&REAL, &VIRTUAL, &PROFILING] {
        events.store(0, Order::Release);
    }
    pyaot_pending_signals.store(0, Order::Release);
    WRITE_ERROR.store(0, Order::Release);
}

fn handler(signal: i32) -> Py<libc::sigaction> {
    // SAFETY: a null new action queries the disposition without changing it.
    unsafe {
        let mut action = std::mem::zeroed();
        if libc::sigaction(signal, ptr::null(), &mut action) < 0 {
            return Err(os_error(io::Error::last_os_error()));
        }
        Ok(action)
    }
}
fn install(signal: i32, value: libc::sighandler_t) -> Py<()> {
    // SAFETY: the handler is SIG_DFL, SIG_IGN or our static C entry point.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = value;
        if value == record as *const () as usize {
            action.sa_flags = libc::SA_SIGINFO;
        }
        action.sa_mask = empty();
        if libc::sigaction(signal, &action, ptr::null_mut()) < 0 {
            return Err(os_error(io::Error::last_os_error()));
        }
    }
    Ok(())
}

// Avoid losing a signal between testing the flag and entering a blocking
// wait. ppoll atomically restores the original mask during the syscall.
pub fn poll(fds: &mut [libc::pollfd], timeout: Option<Duration>) -> io::Result<usize> {
    let ts = timeout.map(|d| libc::timespec {
        tv_sec: d.as_secs().min(i64::MAX as u64) as i64,
        tv_nsec: i64::from(d.subsec_nanos()),
    });
    let ptr = ts.as_ref().map_or(ptr::null(), ptr::from_ref);
    wait_masked(timeout != Some(Duration::ZERO), |mask| {
        // SAFETY: ppoll can update only the supplied array.
        unsafe { libc::ppoll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, ptr, mask) }
    })
}

pub fn wait_masked(
    blocking: bool,
    wait: impl FnOnce(*const libc::sigset_t) -> i32,
) -> io::Result<usize> {
    let mask = blocking.then(block_for_launcher);
    let result = if pending() {
        Err(io::ErrorKind::Interrupted.into())
    } else {
        let n = wait(mask.as_ref().map_or(ptr::null(), ptr::from_ref));
        if n < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    };
    if let Some(old) = mask {
        // SAFETY: restore the mask on every return, including EINTR.
        unsafe {
            libc::pthread_sigmask(libc::SIG_SETMASK, &old, ptr::null_mut());
        }
    }
    result
}

impl Vm {
    pub fn check_signals(&mut self) -> Py<()> {
        if !pending() {
            return Ok(());
        }
        let pending = pyaot_pending_signals.load(Order::Acquire);
        for n in 1..=64 {
            let bit = 1u64 << (n - 1);
            if pending & bit == 0 {
                continue;
            }
            if pyaot_pending_signals.fetch_and(!bit, Order::AcqRel) & bit == 0 {
                continue;
            }
            // A canceled tick can leave a stale notification bit. Consume
            // the source flags atomically to retain a concurrent user signal.
            let source = timer_events(n).map_or(EXPLICIT, |events| {
                if self.signals.handling_timers & bit != 0 {
                    // Same-timer ticks wait. User signals may reenter.
                    events.fetch_and(TICK, Order::AcqRel) & EXPLICIT
                } else {
                    events.swap(0, Order::AcqRel)
                }
            });
            if source == 0 {
                continue;
            }
            if let Some(callback) = self.signals.handlers.get(&n).cloned() {
                let frame = if self.stack.is_empty() {
                    V::NONE
                } else {
                    self.visible_frame(0)?
                };
                if source & TICK != 0 {
                    self.signals.handling_timers |= bit;
                }
                let result = self.call(&callback, &[V::int(n.into()), frame], &Kw::new());
                if source & TICK != 0 {
                    self.signals.finish_timer(n, false);
                }
                result?;
            } else if n == libc::SIGINT {
                return Err(err("KeyboardInterrupt", ""));
            }
        }
        let code = WRITE_ERROR.swap(0, Order::AcqRel);
        if code != 0 && (self.signals.warn_full || code != libc::EAGAIN) {
            let error = os_error(io::Error::from_raw_os_error(code));
            self.unraisable(
                "Exception ignored while trying to write to the signal wakeup fd",
                &error,
                &V::NONE,
            );
        }
        Ok(())
    }
    pub fn interruptible_sleep(&mut self, duration: Duration) -> Py<()> {
        let start = Instant::now();
        loop {
            let remaining = duration.saturating_sub(start.elapsed());
            match poll(&mut [], Some(remaining)) {
                Ok(_) => return self.check_signals(),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => self.check_signals()?,
                Err(e) => return Err(os_error(e)),
            }
        }
    }
}

impl Vm {
    pub fn init_signal_module(&mut self, attrs: &V) -> Py<()> {
        for name in "default_int_handler signal getsignal alarm getitimer setitimer pause raise_signal pthread_kill siginterrupt strsignal valid_signals set_wakeup_fd pthread_sigmask sigpending sigwait sigwaitinfo sigtimedwait _interrupt_main pidfd_send_signal".split_whitespace(){
            attrs.put(name,V::native(format!("_signal.{name}")));
        }
        if handler(libc::SIGINT).is_ok_and(|h| h.sa_sigaction == record as *const () as usize) {
            self.signals
                .handlers
                .entry(libc::SIGINT)
                .or_insert_with(|| attrs.attr("default_int_handler").unwrap());
        }
        macro_rules! constants{($($key:ident),* $(,)?)=>{$(attrs.put(stringify!($key),V::int(libc::$key.into()));)*}}
        constants!(
            SIGHUP,
            SIGINT,
            SIGQUIT,
            SIGILL,
            SIGTRAP,
            SIGABRT,
            SIGIOT,
            SIGBUS,
            SIGFPE,
            SIGKILL,
            SIGUSR1,
            SIGSEGV,
            SIGUSR2,
            SIGPIPE,
            SIGALRM,
            SIGTERM,
            SIGSTKFLT,
            SIGCHLD,
            SIGCONT,
            SIGSTOP,
            SIGTSTP,
            SIGTTIN,
            SIGTTOU,
            SIGURG,
            SIGXCPU,
            SIGXFSZ,
            SIGVTALRM,
            SIGPROF,
            SIGWINCH,
            SIGIO,
            SIGPOLL,
            SIGPWR,
            SIGSYS,
            SIG_BLOCK,
            SIG_UNBLOCK,
            SIG_SETMASK,
            ITIMER_REAL,
            ITIMER_VIRTUAL,
            ITIMER_PROF
        );
        for (name, value) in [
            ("SIGRTMIN", libc::SIGRTMIN()),
            ("SIGRTMAX", libc::SIGRTMAX()),
            ("NSIG", libc::SIGRTMAX() + 1),
            ("SIG_DFL", 0),
            ("SIG_IGN", 1),
            ("SIGCLD", libc::SIGCHLD),
        ] {
            attrs.put(name, V::int(value.into()));
        }
        let records = self.import("_osrecords")?;
        for name in ["ItimerError", "struct_siginfo"] {
            let cls = self.get_attr(&records, name)?;
            self.classes.insert(name.to_owned(), cls.clone());
            attrs.put(name, cls);
        }
        Ok(())
    }

    fn signum(&mut self, v: &V) -> Py<i32> {
        let n = self.index(v)?;
        if !(1..=i64::from(libc::SIGRTMAX())).contains(&n) {
            return Err(value_error("signal number out of range"));
        }
        Ok(n as i32)
    }
    fn signal_handler(&self, n: i32) -> Py {
        if let Some(cb) = self.signals.handlers.get(&n) {
            return Ok(cb.clone());
        }
        if n > 31 && n < libc::SIGRTMIN() {
            return Ok(V::NONE);
        }
        Ok(match handler(n)?.sa_sigaction {
            libc::SIG_DFL => V::int(0),
            libc::SIG_IGN => V::int(1),
            _ => V::NONE,
        })
    }
    fn set_wakeup(&mut self, args: &[V], kw: &Kw) -> Py {
        arity("set_wakeup_fd", args, 1, 1)?;
        keywords("set_wakeup_fd", kw, &["warn_on_full_buffer"])?;
        let warn = kw
            .get("warn_on_full_buffer")
            .map(|v| self.truth(v))
            .transpose()?
            .unwrap_or(true);
        let fd = self.fd_from(&args[0])?;
        let new = if fd == -1 {
            None
        } else {
            let handle = self.file_handle(fd)?;
            let file = handle.borrow();
            let file = file.as_ref().unwrap();
            // SAFETY: F_GETFL takes no additional arguments.
            let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
            if flags < 0 {
                return Err(os_error(io::Error::last_os_error()));
            }
            if flags & libc::O_NONBLOCK == 0 {
                return Err(value_error(format!(
                    "the fd {fd} must be in non-blocking mode"
                )));
            }
            Some((fd, file.as_fd().try_clone_to_owned().map_err(os_error)?))
        };
        let old = self.signals.wakeup.as_ref().map_or(-1, |x| x.0);
        WAKEUP.store(new.as_ref().map_or(-1, |x| x.1.as_raw_fd()), Order::Release);
        self.signals.wakeup = new;
        self.signals.warn_full = warn;
        Ok(V::int(old.into()))
    }
    pub fn signal_op(&mut self, name: &str, args: &[V], kw: &Kw) -> Py {
        if name == "set_wakeup_fd" {
            return self.set_wakeup(args, kw);
        }
        no_kw(name, kw)?;
        match name {
            "default_int_handler" => {
                arity(name, args, 2, 2)?;
                Err(err("KeyboardInterrupt", ""))
            }
            "getsignal" => {
                arity(name, args, 1, 1)?;
                let n = self.signum(&args[0])?;
                self.signal_handler(n)
            }
            "signal" => {
                arity(name, args, 2, 2)?;
                let n = self.signum(&args[0])?;
                let value = &args[1];
                let action = if self.is_callable(value)? {
                    record as *const () as usize
                } else if value.storage().is_int() && value.as_i64()? == libc::SIG_DFL as i64 {
                    libc::SIG_DFL
                } else if value.storage().is_int() && value.as_i64()? == libc::SIG_IGN as i64 {
                    libc::SIG_IGN
                } else {
                    return Err(ty(
                        "signal handler must be signal.SIG_IGN, signal.SIG_DFL, or a callable object",
                    ));
                };
                self.check_signals()?;
                let old = self.signal_handler(n)?;
                install(n, action)?;
                if action == record as *const () as usize {
                    self.signals.handlers.insert(n, value.clone());
                } else {
                    self.signals.handlers.remove(&n);
                    if let Some(events) = timer_events(n) {
                        events.store(0, Order::Release);
                    }
                    pyaot_pending_signals.fetch_and(!(1u64 << (n - 1)), Order::AcqRel);
                }
                Ok(old)
            }
            "siginterrupt" => {
                arity(name, args, 2, 2)?;
                let n = self.signum(&args[0])?;
                let mut action = handler(n)?;
                if self.truth(&args[1])? {
                    action.sa_flags &= !libc::SA_RESTART
                } else {
                    action.sa_flags |= libc::SA_RESTART
                }
                // SAFETY: update only the restart flag on a valid disposition.
                if unsafe { libc::sigaction(n, &action, ptr::null_mut()) } < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                ok()
            }
            "raise_signal" | "pthread_kill" | "_interrupt_main" => {
                let thread = name == "pthread_kill";
                let count = if thread { 2 } else { 1 };
                arity(name, args, count, count)?;
                let n = self.signum(&args[count - 1])?;
                if name == "_interrupt_main" {
                    // _thread.interrupt_main simulates delivery to an installed
                    // handler. It never invokes a fatal default disposition.
                    if self.signals.handlers.contains_key(&n)
                        || handler(n)?.sa_sigaction == record as *const () as usize
                    {
                        enqueue(n, EXPLICIT)
                    }
                } else {
                    if thread {
                        self.audit("signal.pthread_kill", args)?;
                        // SAFETY: a numeric Python identifier is not a pthread_t.
                        if self.index(&args[0])? != i64::from(unsafe { libc::gettid() }) {
                            return Err(os_error(io::Error::from_raw_os_error(libc::ESRCH)));
                        }
                    }
                    // SAFETY: raise delivers to the current execution thread.
                    let rc = unsafe { libc::raise(n) };
                    if rc != 0 {
                        return Err(os_error(io::Error::from_raw_os_error(rc)));
                    }
                }
                self.check_signals()?;
                ok()
            }
            _ => self.posix_signal(name, args),
        }
    }
}
