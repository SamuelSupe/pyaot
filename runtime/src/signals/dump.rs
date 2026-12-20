//! Asynchronous stack dumps for a single executing Python thread. A signal
//! handler must not touch Rc, RefCell, a lock, or the unwinding machinery.
//! Publish only atomic (function, line) pairs and immutable UTF-8 labels.
//! The watchdog never enters the VM or borrows its file descriptor table.
use super::*;
use std::{
    fs::File,
    io::Write,
    sync::{
        OnceLock,
        atomic::{AtomicU8, AtomicUsize},
        mpsc,
    },
    thread,
};

const FATAL: [i32; 5] = [
    libc::SIGSEGV,
    libc::SIGFPE,
    libc::SIGABRT,
    libc::SIGBUS,
    libc::SIGILL,
];
const FRAME_CAP: usize = 8192;
static SITES: [AtomicU64; FRAME_CAP] = [const { AtomicU64::new(0) }; FRAME_CAP];
static DEPTH: AtomicUsize = AtomicUsize::new(0);
static FILES: [AtomicI32; 65] = [const { AtomicI32::new(-1) }; 65];
static CHAIN: [AtomicU8; 65] = [const { AtomicU8::new(0) }; 65];
static LABELS: OnceLock<Vec<(String, String)>> = OnceLock::new();
const HEADER: &[u8] = b"Current thread (most recent call first):\n";

struct Registration {
    previous: libc::sigaction,
    file: OwnedFd,
}
struct Timer {
    stop: mpsc::Sender<()>,
    task: thread::JoinHandle<()>,
}
#[derive(Default)]
pub struct Dumps {
    pub active: bool,
    fatal: bool,
    signals: HashMap<i32, Registration>,
    timer: Option<Timer>,
}

// All Rust allocation and formatting happens outside the signal handler.
fn prepare(vm: &Vm) {
    LABELS.get_or_init(|| {
        vm.program
            .functions
            .iter()
            .map(|c| {
                (
                    format!("  File \"{}\", line ", vm.base.join(&c.file).display()),
                    format!(" in {}\n", c.name),
                )
            })
            .collect()
    });
    for (index, s) in vm.stack.iter().enumerate() {
        site(
            index + 1,
            s.code,
            vm.program.functions[s.code as usize]
                .positions
                .get(s.position as usize)
                .map_or(0, |p| p[0]),
        );
    }
    depth(vm.stack.len());
}
pub fn site(depth: usize, code: u32, line: u32) {
    if let Some(slot) = SITES.get(depth.wrapping_sub(1)) {
        slot.store((u64::from(code) << 32) | u64::from(line), Order::Release);
    }
}
pub fn depth(n: usize) {
    DEPTH.store(n, Order::Release)
}

fn write_bytes(fd: i32, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        // SAFETY: write is async-signal-safe. All buffers are either frozen
        // for the duration of the process or local to this call.
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        if n <= 0 {
            return;
        }
        bytes = &bytes[n as usize..];
    }
}
fn trace(fd: i32) {
    let Some(labels) = LABELS.get() else { return };
    write_bytes(fd, HEADER);
    let depth = DEPTH.load(Order::Acquire);
    let end = depth.min(FRAME_CAP);
    if depth > FRAME_CAP {
        write_bytes(fd, b"  ...\n")
    }
    for slot in SITES[..end].iter().rev().take(100) {
        let packed = slot.load(Order::Acquire);
        let Some((prefix, suffix)) = labels.get((packed >> 32) as usize) else {
            continue;
        };
        write_bytes(fd, prefix.as_bytes());
        let mut line = packed as u32;
        let mut digits = [0u8; 10];
        let mut offset = digits.len();
        loop {
            offset -= 1;
            digits[offset] = b'0' + (line % 10) as u8;
            line /= 10;
            if line == 0 {
                break;
            }
        }
        write_bytes(fd, &digits[offset..]);
        write_bytes(fd, suffix.as_bytes());
    }
    if end > 100 {
        write_bytes(fd, b"  ...\n")
    }
}

extern "C" fn report(signal: i32) {
    let index = signal as usize;
    if index >= FILES.len() {
        return;
    }
    // SAFETY: the signal interrupted this same thread. Preserve its errno.
    unsafe {
        let errno = libc::__errno_location();
        let saved = *errno;
        let fd = FILES[index].load(Order::Acquire);
        if fd >= 0 {
            if FATAL.contains(&signal) {
                write_bytes(
                    fd,
                    match signal {
                        libc::SIGSEGV => b"Fatal Python error: Segmentation fault\n\n",
                        libc::SIGFPE => b"Fatal Python error: Floating-point exception\n\n",
                        libc::SIGABRT => b"Fatal Python error: Aborted\n\n",
                        libc::SIGBUS => b"Fatal Python error: Bus error\n\n",
                        _ => b"Fatal Python error: Illegal instruction\n\n",
                    },
                );
            }
            trace(fd);
        }
        match CHAIN[index].load(Order::Acquire) {
            // SA_RESETHAND restored the default action upon entry. Deliver
            // the original signal after this handler returns.
            1 => {
                libc::raise(signal);
            }
            2 => enqueue(signal, EXPLICIT),
            _ => {}
        }
        *errno = saved;
    }
}
impl Dumps {
    fn register(&mut self, signal: i32, file: OwnedFd, fatal: bool, chain: bool) -> Py<()> {
        let current = handler(signal)?;
        let original = self.signals.get(&signal).map_or(current, |r| r.previous);
        let next = if fatal || chain && original.sa_sigaction == libc::SIG_DFL {
            1
        } else if !chain || original.sa_sigaction == libc::SIG_IGN {
            0
        } else if original.sa_sigaction == record as *const () as usize {
            2
        } else {
            return Err(err(
                "RuntimeError",
                "cannot chain an external native signal handler",
            ));
        };
        let mut action = current;
        action.sa_sigaction = report as *const () as usize;
        action.sa_flags =
            libc::SA_RESTART | libc::SA_ONSTACK | if next == 1 { libc::SA_RESETHAND } else { 0 };
        action.sa_mask = empty();
        let idx = signal as usize;
        // SAFETY: this action references a process-static handler, and
        // previous dispositions are restored before dropping owned fds.
        if unsafe { libc::sigaction(signal, &action, ptr::null_mut()) } < 0 {
            return Err(os_error(io::Error::last_os_error()));
        }
        CHAIN[idx].store(next, Order::Release);
        FILES[idx].store(file.as_raw_fd(), Order::Release);
        self.signals.insert(
            signal,
            Registration {
                previous: original,
                file,
            },
        );
        self.active = true;
        Ok(())
    }
    fn unregister(&mut self, signal: i32) -> bool {
        let Some(reg) = self.signals.remove(&signal) else {
            return false;
        };
        if handler(signal).is_ok_and(|a| a.sa_sigaction == report as *const () as usize) {
            // SAFETY: only restore our own registration. Another component
            // may have installed a newer handler since register().
            unsafe {
                libc::sigaction(signal, &reg.previous, ptr::null_mut());
            }
        }
        FILES[signal as usize].store(-1, Order::Release);
        drop(reg.file);
        self.active = self.timer.is_some() || !self.signals.is_empty();
        true
    }
    fn cancel(&mut self) {
        if let Some(timer) = self.timer.take() {
            let _ = timer.stop.send(());
            let _ = timer.task.join();
        }
        self.active = !self.signals.is_empty();
    }
    fn schedule(&mut self, fd: OwnedFd, duration: Duration, repeat: bool, exit: bool) -> Py {
        self.cancel();
        let (stop, rx) = mpsc::channel();
        let secs = duration.as_secs();
        let banner = format!(
            "Timeout ({:01}:{:02}:{:02}.{:06})!\n",
            secs / 3600,
            secs / 60 % 60,
            secs % 60,
            duration.subsec_micros()
        );
        let old = block_for_launcher();
        let task = thread::Builder::new()
            .name("pyaot-watchdog".into())
            .spawn(move || {
                while matches!(
                    rx.recv_timeout(duration),
                    Err(mpsc::RecvTimeoutError::Timeout)
                ) {
                    write_bytes(fd.as_raw_fd(), banner.as_bytes());
                    trace(fd.as_raw_fd());
                    // SAFETY: the user explicitly requested immediate process exit.
                    if exit {
                        unsafe { libc::_exit(1) }
                    }
                    if !repeat {
                        break;
                    }
                }
            });
        // SAFETY: restore the caller's exact mask even if thread creation failed.
        unsafe {
            libc::pthread_sigmask(libc::SIG_SETMASK, &old, ptr::null_mut());
        }
        self.timer = Some(Timer {
            stop,
            task: task.map_err(os_error)?,
        });
        self.active = true;
        ok()
    }
}
impl Drop for Dumps {
    fn drop(&mut self) {
        self.cancel();
        while let Some(&key) = self.signals.keys().next() {
            self.unregister(key);
        }
    }
}

impl Vm {
    fn dump_file(&mut self, requested: Option<&V>) -> Py<OwnedFd> {
        let file = requested
            .filter(|v| !v.is_none())
            .cloned()
            .or_else(|| self.modules.attr("sys")?.attrs()?.attr("stderr"))
            .unwrap_or_default();
        if file.is_none() {
            return Err(err("RuntimeError", "sys.stderr is None"));
        }
        let fd = self.fildes(&file)?;
        if !file.is_int() {
            let _ = self.call_method(&file, "flush", &[]);
        }
        let handle = self.file_handle(fd)?;
        handle
            .borrow()
            .as_ref()
            .unwrap()
            .as_fd()
            .try_clone_to_owned()
            .map_err(os_error)
    }
    pub fn dump_op(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        let validate = |vm: &mut Vm, threads: Option<&V>| -> Py<()> {
            if let Some(max) = threads
                && vm.index(max)? <= 0
            {
                return Err(value_error("max_threads must be greater than 0"));
            }
            Ok(())
        };
        match n {
            "enable" | "dump_traceback" => {
                let enable = n == "enable";
                arity(n, args, 0, if enable { 3 } else { 2 })?;
                let (file, all, c_stack, max) = if enable {
                    let [file, all, c_stack, max] = named(
                        n,
                        args,
                        kw,
                        ["file", "all_threads", "c_stack", "max_threads"],
                        0,
                    )?;
                    (file, all, c_stack, max)
                } else {
                    let [file, all, max] =
                        named(n, args, kw, ["file", "all_threads", "max_threads"], 0)?;
                    (file, all, None, max)
                };
                validate(self, max)?;
                for v in [all, c_stack].into_iter().flatten() {
                    self.truth(v)?;
                }
                let dest = self.dump_file(file)?;
                prepare(self);
                if !enable {
                    trace(dest.as_raw_fd());
                    return ok();
                }
                let dumps = &mut self.signals.dumps;
                let copies = FATAL
                    .map(|_| dest.try_clone())
                    .into_iter()
                    .collect::<io::Result<Vec<_>>>()
                    .map_err(os_error)?;
                for (sig, fd) in FATAL.into_iter().zip(copies) {
                    if let Err(e) = dumps.register(sig, fd, true, false) {
                        for previous in FATAL {
                            dumps.unregister(previous);
                        }
                        dumps.fatal = false;
                        return Err(e);
                    }
                }
                dumps.fatal = true;
                ok()
            }
            "dump_c_stack" => {
                let [file] = named(n, args, kw, ["file"], 0)?;
                let mut out = File::from(self.dump_file(file)?);
                writeln!(
                    out,
                    "Native stack (most recent call first):\n{}",
                    std::backtrace::Backtrace::force_capture()
                )
                .map_err(os_error)?;
                ok()
            }
            "register" | "unregister" => {
                arity(
                    n,
                    args,
                    if n == "register" { 0 } else { 1 },
                    if n == "register" { 4 } else { 1 },
                )?;
                if n == "unregister" {
                    no_kw(n, kw)?;
                }
                let [sig, file, all, chain, max] = named(
                    n,
                    args,
                    kw,
                    ["signum", "file", "all_threads", "chain", "max_threads"],
                    1,
                )?;
                let signal = self.signum(sig.unwrap())?;
                if FATAL.contains(&signal) {
                    return Err(err(
                        "RuntimeError",
                        "signal cannot be registered, use enable() instead",
                    ));
                }
                if n == "unregister" {
                    return Ok(V::bool(self.signals.dumps.unregister(signal)));
                }
                validate(self, max)?;
                if let Some(v) = all {
                    self.truth(v)?;
                }
                let chain = chain.map(|v| self.truth(v)).transpose()?.unwrap_or(false);
                let fd = self.dump_file(file)?;
                prepare(self);
                self.signals.dumps.register(signal, fd, false, chain)?;
                ok()
            }
            "dump_traceback_later" => {
                arity(n, args, 0, 4)?;
                let [timeout, repeat, file, exit, max] = named(
                    n,
                    args,
                    kw,
                    ["timeout", "repeat", "file", "exit", "max_threads"],
                    1,
                )?;
                validate(self, max)?;
                let secs = self.real(timeout.unwrap())?;
                if secs <= 0.0 {
                    return Err(value_error("timeout must be greater than 0"));
                }
                if secs >= i64::MAX as f64 / 1e9 {
                    return Err(overflow("timestamp out of range"));
                }
                let duration = Duration::try_from_secs_f64(secs)
                    .map_err(|_| value_error("invalid timeout"))?;
                if duration.is_zero() {
                    return Err(value_error("timeout must be greater than 0"));
                }
                let repeat = repeat.map(|v| self.truth(v)).transpose()?.unwrap_or(false);
                let exit = exit.map(|v| self.truth(v)).transpose()?.unwrap_or(false);
                let fd = self.dump_file(file)?;
                prepare(self);
                self.signals.dumps.schedule(fd, duration, repeat, exit)
            }
            "disable" | "is_enabled" | "cancel_dump_traceback_later" => {
                arity(n, args, 0, 0)?;
                no_kw(n, kw)?;
                let dumps = &mut self.signals.dumps;
                let was = dumps.fatal;
                if n == "cancel_dump_traceback_later" {
                    dumps.cancel();
                    return ok();
                }
                if n == "disable" {
                    for signal in FATAL {
                        dumps.unregister(signal);
                    }
                    dumps.fatal = false;
                }
                Ok(V::bool(was))
            }
            _ => Err(err("AttributeError", n)),
        }
    }
}
