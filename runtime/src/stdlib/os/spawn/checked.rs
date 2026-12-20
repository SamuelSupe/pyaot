//! Some binary translators and instrumentation tools do not share
//! glibc's vfork error word between parent and child.
//! Use an O_CLOEXEC pipe instead. EOF means the image was installed, so
//! exit status 127 remains a valid, unambiguous result of the program.
use super::*;
use std::os::{
    fd::{FromRawFd, OwnedFd},
    unix::ffi::OsStrExt,
};

fn candidates(path: &CString, search: bool) -> io::Result<Vec<CString>> {
    if !search || path.as_bytes().contains(&b'/') || path.as_bytes().is_empty() {
        return Ok(vec![path.clone()]);
    }
    let dirs = std::env::var_os("PATH").unwrap_or_else(|| "/bin:/usr/bin".into());
    std::env::split_paths(&dirs)
        .map(|dir| {
            let full = dir.join(std::ffi::OsStr::from_bytes(path.as_bytes()));
            CString::new(full.as_os_str().as_bytes()).map_err(io::Error::other)
        })
        .collect()
}

fn error_pipe(actions: &[Action]) -> io::Result<(OwnedFd, OwnedFd)> {
    let mut pair = [0; 2];
    // SAFETY: two slots are available. Each returned descriptor is owned once.
    let (read, mut write) = unsafe {
        if libc::pipe2(pair.as_mut_ptr(), libc::O_CLOEXEC) < 0 {
            return Err(io::Error::last_os_error());
        }
        (OwnedFd::from_raw_fd(pair[0]), OwnedFd::from_raw_fd(pair[1]))
    };
    loop {
        let fd = write.as_raw_fd();
        let used = actions.iter().any(|action| match action {
            Action::Open(to, ..) | Action::Close(to) | Action::Dup2(_, to) => *to == fd,
            Action::CloseFrom(_) => false,
        });
        if fd >= 3 && !used {
            return Ok((read, write));
        }
        // SAFETY: write is live and F_DUPFD_CLOEXEC returns a new descriptor.
        write = unsafe {
            let next = libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 3.max(fd.saturating_add(1)));
            if next < 0 {
                return Err(io::Error::last_os_error());
            }
            OwnedFd::from_raw_fd(next)
        };
    }
}

struct Child<'a> {
    paths: Vec<CString>,
    actions: &'a [Action],
    argv: &'a [*mut libc::c_char],
    env: &'a [*mut libc::c_char],
    flags: i32,
    group: i32,
    policy: i32,
    param: libc::sched_param,
    defaults: libc::sigset_t,
    mask: libc::sigset_t,
    report: i32,
    close_limit: u32,
}

fn close_limit(actions: &[Action]) -> u32 {
    if !actions.iter().any(|a| matches!(a, Action::CloseFrom(_))) {
        return 0;
    }
    // A translator or an older kernel may lack close_range. Take the
    // bound before fork, including descriptors created by earlier actions.
    let open = std::fs::read_dir("/proc/self/fd")
        .ok()
        .and_then(|entries| {
            entries
                .filter_map(|ent| ent.ok()?.file_name().to_str()?.parse::<u32>().ok())
                .max()
        })
        .unwrap_or_else(|| {
            // SAFETY: sysconf has no pointer arguments.
            u32::try_from(unsafe { libc::sysconf(libc::_SC_OPEN_MAX) }).unwrap_or(1_048_576)
        });
    actions
        .iter()
        .filter_map(|a| match a {
            Action::Open(fd, ..) | Action::Dup2(_, fd) => u32::try_from(*fd).ok(),
            _ => None,
        })
        .fold(open, u32::max)
        .saturating_add(1)
}

fn errno() -> i32 {
    // SAFETY: glibc provides a live pointer to the calling thread's errno.
    unsafe { *libc::__errno_location() }
}

impl Child<'_> {
    fn close_span(&self, first: u32, last: u32) -> i32 {
        if first > last {
            return 0;
        }
        // SAFETY: this runs in the child, on ranges excluding the error pipe.
        unsafe {
            if libc::syscall(libc::SYS_close_range, first, last, 0u32) == 0 {
                return 0;
            }
            let code = errno();
            if code != libc::ENOSYS {
                return code;
            }
            for fd in first..last.saturating_add(1).min(self.close_limit) {
                libc::close(fd as i32);
            }
        }
        0
    }
    // Only async-signal-safe operations between fork and execve/_exit.
    // No Python values, destructors, allocation or formatting in this path.
    fn execute(&self) -> i32 {
        // SAFETY: the parent prepares all arrays, C strings and signal sets.
        // Descriptors are changed only in the post-fork child.
        unsafe {
            let mut dfl: libc::sigaction = std::mem::zeroed();
            dfl.sa_sigaction = libc::SIG_DFL;
            libc::sigemptyset(&mut dfl.sa_mask);
            for sig in 1..=64 {
                let mut old: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(sig, ptr::null(), &mut old) != 0 {
                    continue;
                }
                if old.sa_sigaction != libc::SIG_DFL
                    && (old.sa_sigaction != libc::SIG_IGN
                        || libc::sigismember(&self.defaults, sig) == 1)
                    && libc::sigaction(sig, &dfl, ptr::null_mut()) < 0
                {
                    return errno();
                }
            }
            if self.flags & libc::POSIX_SPAWN_SETSCHEDULER != 0 {
                if libc::sched_setscheduler(0, self.policy, &self.param) < 0 {
                    return errno();
                }
            } else if self.flags & libc::POSIX_SPAWN_SETSCHEDPARAM != 0
                && libc::sched_setparam(0, &self.param) < 0
            {
                return errno();
            }
            if self.flags & i32::from(libc::POSIX_SPAWN_SETSID) != 0 && libc::setsid() < 0 {
                return errno();
            }
            if self.flags & libc::POSIX_SPAWN_SETPGROUP != 0 && libc::setpgid(0, self.group) < 0 {
                return errno();
            }
            if self.flags & libc::POSIX_SPAWN_RESETIDS != 0
                && (libc::setegid(libc::getgid()) < 0 || libc::seteuid(libc::getuid()) < 0)
            {
                return errno();
            }
            for action in self.actions {
                match *action {
                    Action::Open(fd, ref path, flags, mode) => {
                        libc::close(fd);
                        let file = libc::open(path.as_ptr(), flags, mode);
                        if file < 0 {
                            return errno();
                        }
                        if file != fd {
                            if libc::dup2(file, fd) < 0 {
                                return errno();
                            }
                            libc::close(file);
                        }
                    }
                    Action::Close(fd) => {
                        libc::close(fd);
                    }
                    Action::Dup2(src, dst) => {
                        if src == dst {
                            if libc::fcntl(src, libc::F_SETFD, 0) < 0 {
                                return errno();
                            }
                        } else if libc::dup2(src, dst) < 0 {
                            return errno();
                        }
                    }
                    Action::CloseFrom(low) => {
                        let before = self.close_span(low as u32, self.report as u32 - 1);
                        if before != 0 {
                            return before;
                        }
                        let rest = (low as u32).max(self.report as u32 + 1);
                        let after = self.close_span(rest, u32::MAX);
                        if after != 0 {
                            return after;
                        }
                    }
                }
            }
            if libc::sigprocmask(libc::SIG_SETMASK, &self.mask, ptr::null_mut()) < 0 {
                return errno();
            }
            let mut failure = libc::ENOENT;
            for path in &self.paths {
                libc::execve(
                    path.as_ptr(),
                    self.argv.as_ptr().cast(),
                    self.env.as_ptr().cast(),
                );
                let code = errno();
                match code {
                    libc::EACCES => failure = code,
                    libc::ENOENT
                    | libc::ENOTDIR
                    | libc::ESTALE
                    | libc::ENODEV
                    | libc::ETIMEDOUT
                        if self.paths.len() > 1 => {}
                    _ => return code,
                }
            }
            failure
        }
    }
}

pub(super) fn spawn(
    path: &CString,
    search: bool,
    actions: &[Action],
    attrs: &Attributes,
    argv: &[*mut libc::c_char],
    env: &[*mut libc::c_char],
) -> io::Result<i32> {
    use std::io::Read;
    let paths = candidates(path, search)?;
    let (read, write) = error_pipe(actions)?;
    let report = write.as_raw_fd();
    let pid;
    // SAFETY: every getter reads an initialized glibc record and copies into
    // a valid out parameter. The child exits without returning to Rust.
    unsafe {
        let mut child = Child {
            paths,
            actions,
            argv,
            env,
            report,
            close_limit: close_limit(actions),
            group: 0,
            policy: 0,
            flags: 0,
            param: std::mem::zeroed(),
            defaults: std::mem::zeroed(),
            mask: std::mem::zeroed(),
        };
        let mut flags = 0;
        libc::posix_spawnattr_getflags(&attrs.0, &mut flags);
        child.flags = i32::from(flags);
        libc::posix_spawnattr_getpgroup(&attrs.0, &mut child.group);
        libc::posix_spawnattr_getschedpolicy(&attrs.0, &mut child.policy);
        libc::posix_spawnattr_getschedparam(&attrs.0, &mut child.param);
        libc::posix_spawnattr_getsigdefault(&attrs.0, &mut child.defaults);
        libc::posix_spawnattr_getsigmask(&attrs.0, &mut child.mask);
        let mut all = std::mem::zeroed();
        let mut saved = std::mem::zeroed();
        libc::sigfillset(&mut all);
        let rc = libc::pthread_sigmask(libc::SIG_SETMASK, &all, &mut saved);
        if rc != 0 {
            return Err(io::Error::from_raw_os_error(rc));
        }
        if child.flags & libc::POSIX_SPAWN_SETSIGMASK == 0 {
            child.mask = saved;
        }
        pid = libc::fork();
        if pid == 0 {
            libc::close(read.as_raw_fd());
            let code = child.execute();
            // An errno fits in one atomic pipe write.
            while libc::write(report, ptr::from_ref(&code).cast(), size_of::<i32>()) < 0
                && errno() == libc::EINTR
            {}
            libc::_exit(127);
        }
        let failure = errno();
        libc::pthread_sigmask(libc::SIG_SETMASK, &saved, ptr::null_mut());
        if pid < 0 {
            return Err(io::Error::from_raw_os_error(failure));
        }
    }
    drop(write);
    let mut input = std::fs::File::from(read);
    let mut bytes = [0; size_of::<i32>()];
    let received = loop {
        match input.read(&mut bytes) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            res => break res?,
        }
    };
    if received == 0 {
        return Ok(pid);
    }
    // SAFETY: a failed exec is still our child and will immediately _exit.
    unsafe { while libc::waitpid(pid, ptr::null_mut(), 0) < 0 && errno() == libc::EINTR {} }
    if received != bytes.len() {
        return Err(io::Error::other("incomplete child error"));
    }
    Err(io::Error::from_raw_os_error(i32::from_ne_bytes(bytes)))
}
