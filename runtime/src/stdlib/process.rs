//! Linux process support for the compiled subprocess module. Std handles and
//! pass_fds are resolved through the runtime's descriptor table before spawning.
use super::*;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::{
    ffi::{OsStrExt, OsStringExt},
    process::CommandExt,
};
use std::process::{Command, Stdio};
mod callback;
use callback::ChildOptions;

fn io_code(n: i32) -> V {
    os_error(io::Error::from_raw_os_error(n))
}
fn open_pidfd(pid: i32, flags: i32) -> Py<std::fs::File> {
    // SAFETY: the syscall takes only integer arguments. Success transfers
    // ownership of exactly one descriptor to the returned file.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, flags) } as i32;
    if fd < 0 {
        return Err(os_error(io::Error::last_os_error()));
    }
    let file = unsafe { std::fs::File::from_raw_fd(fd) };
    Ok(file)
}

#[derive(Default)]
pub(crate) struct ProcessLineage {
    launcher: Option<i32>,
    fork_parent: Option<i32>,
    pub(super) broker: Option<i32>,
}

impl ProcessLineage {
    pub(super) fn worker(&mut self, peer: i32) {
        self.launcher = Some(peer);
    }

    pub(super) fn after_fork(&mut self, owner: i32) {
        // A worker forked by the broker has both a kernel parent and a
        // verified launcher. A subsequent fork starts a new relationship.
        self.broker = None;
        if self.fork_parent.replace(owner).is_some() {
            self.launcher = None;
        }
    }

    pub(super) fn reaped(&mut self, pid: i32) {
        if self.broker == Some(pid) {
            self.broker = None;
        }
    }

    fn parent_of(pid: i32) -> Option<i32> {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        status
            .lines()
            .find_map(|line| line.strip_prefix("PPid:"))?
            .trim()
            .parse()
            .ok()
    }

    fn signal_relative(&self, pid: i32, signal: i32) -> Py<()> {
        let ancestor = self.fork_parent == Some(pid) || self.launcher == Some(pid);
        if pid <= 0 || (!ancestor && self.broker.is_none()) {
            return Err(io_code(libc::ESRCH));
        }
        // Pin the recipient before checking ancestry. This prevents a reused
        // PID from receiving the signal if a process exits during validation.
        let fd = open_pidfd(pid, 0)?;
        if ancestor {
            // SAFETY: getppid has no preconditions.
            let parent = unsafe { libc::getppid() };
            if self.fork_parent.or(self.launcher) != Some(parent)
                || (pid != parent
                    && (Self::parent_of(parent) != Some(pid)
                        || unsafe { libc::getppid() } != parent))
            {
                return Err(io_code(libc::ESRCH));
            }
        } else if let Some(broker) = self.broker {
            // The broker owns waitpid. Only its immediate children belong
            // to this launcher, never an arbitrary PID from a payload.
            if Self::parent_of(pid) != Some(broker)
                || Self::parent_of(broker) != Some(std::process::id() as i32)
            {
                return Err(io_code(libc::ESRCH));
            }
        }
        signals::send_pidfd(fd.as_raw_fd(), signal, 0)
    }
}

fn checked(value: &OsStr) -> Py<()> {
    if value.as_bytes().contains(&0) {
        Err(value_error("embedded null byte"))
    } else {
        Ok(())
    }
}

impl Vm {
    pub(crate) fn process_int(&mut self, value: &V) -> Py<i32> {
        i32::try_from(self.index(value)?)
            .map_err(|_| overflow("Python int too large to convert to C int"))
    }

    fn child_stdio(&mut self, value: &V) -> Py<Stdio> {
        let fd = self.fd_from(value)?;
        if fd == -1 {
            return Ok(Stdio::inherit());
        }
        let h = self.file_handle(fd)?;
        let file = h
            .borrow()
            .as_ref()
            .ok_or_else(|| io_code(libc::EBADF))?
            .try_clone()
            .map_err(os_error)?;
        Ok(file.into())
    }
    pub(super) fn argv(&mut self, values: &V) -> Py<Vec<OsString>> {
        self.collect_iter(values)?
            .into_iter()
            .map(|v| {
                let path = self.path(&v)?.into_os_string();
                checked(&path)?;
                Ok(path)
            })
            .collect()
    }
    pub(super) fn spawn_child(&mut self, args: &[V], kw: &Kw) -> Py {
        no_kw("fork_exec", kw)?;
        arity("fork_exec", args, 22, 22)?;
        let [
            arguments,
            paths,
            close,
            keep,
            cwd,
            env,
            input,
            to_child,
            from_child,
            output,
            from_error,
            error,
            reader,
            report,
            restore,
            session,
            group,
            gid,
            gids,
            uid,
            mask,
            preexec,
        ] = args
        else {
            unreachable!()
        };
        let report = self.fd_from(report)?;
        let mut pass = vec![];
        let mut prev = -1;
        for v in self.collect_iter(keep)? {
            let bad = || value_error("bad value(s) in fds_to_keep");
            let fd = i32::try_from(v.storage().as_i64().map_err(|_| bad())?).map_err(|_| bad())?;
            if fd <= prev {
                return Err(bad());
            }
            prev = fd;
            if fd >= 3 && fd != report {
                pass.push(fd);
            }
        }
        let argv = self.argv(arguments)?;
        if argv.is_empty() {
            return Err(value_error("argv must not be empty"));
        }
        let programs = self.argv(paths)?;
        let cwd = if cwd.is_none() {
            None
        } else {
            let p = self.path(cwd)?;
            checked(p.as_os_str())?;
            if !std::fs::metadata(&p)
                .map_err(|e| descriptors::path_error(e, &p))?
                .is_dir()
            {
                return Err(descriptors::path_error(
                    io::Error::from_raw_os_error(libc::ENOTDIR),
                    &p,
                ));
            }
            Some(p)
        };
        let environ = if env.is_none() {
            None
        } else {
            let mut pairs = vec![];
            for item in self.argv(env)? {
                let buf = item.into_vec();
                let sep = buf
                    .iter()
                    .position(|b| *b == b'=')
                    .filter(|p| *p != 0)
                    .ok_or_else(|| value_error("illegal environment variable name"))?;
                pairs.push((
                    OsString::from_vec(buf[..sep].to_vec()),
                    OsString::from_vec(buf[sep + 1..].to_vec()),
                ));
            }
            Some(pairs)
        };
        let close = self.truth(close)?;
        let restore = self.truth(restore)?;
        let session = self.truth(session)?;
        let pgid = self.process_int(group)?;
        let mask = self.process_int(mask)?;
        let id = |v: &V| -> Py<Option<u32>> {
            if v.is_none() {
                Ok(None)
            } else {
                Ok(Some(
                    u32::try_from(v.as_i64()?).map_err(|_| overflow("id out of range"))?,
                ))
            }
        };
        let gid = id(gid)?;
        let uid = id(uid)?;
        let groups = if gids.is_none() {
            None
        } else {
            let mut list = vec![];
            for v in self.collect_iter(gids)? {
                list.push(id(&v)?.ok_or_else(|| ty("expected group id"))?);
            }
            Some(list)
        };
        for &fd in &pass {
            self.file_handle(fd)?;
        }
        let options = ChildOptions {
            restore,
            session,
            pgid,
            mask,
            gid,
            uid,
            groups,
        };
        if !preexec.is_none() {
            let request = callback::Request {
                argv,
                programs,
                cwd,
                environ,
                options,
                close,
                pass,
                report,
                streams: [input, output, error],
                parent_fds: [to_child, from_child, from_error, reader],
            };
            return request.spawn(self, preexec);
        }
        let mut first_error = None;
        let mut last_error = None;
        for executable in programs {
            let mut command = Command::new(&executable);
            command.arg0(&argv[0]).args(&argv[1..]);
            if let Some(p) = &cwd {
                command.current_dir(p);
            }
            if let Some(env) = &environ {
                command.env_clear().envs(env.iter().map(|(k, v)| (k, v)));
            }
            command
                .stdin(self.child_stdio(input)?)
                .stdout(self.child_stdio(output)?)
                .stderr(self.child_stdio(error)?);
            let pass = pass.clone();
            let options = options.clone();
            let opened = self
                .descriptors
                .values()
                .filter_map(|h| h.borrow().as_ref().map(AsRawFd::as_raw_fd))
                .filter(|fd| *fd >= 3)
                .collect::<Vec<_>>();
            // SAFETY: only async-signal-safe syscalls, with all buffers allocated
            // before the fork. Keep Rust's internal exec-error pipe CLOEXEC.
            unsafe {
                command.pre_exec(move || {
                    if close
                        && libc::syscall(
                            libc::SYS_close_range,
                            3_u32,
                            u32::MAX,
                            libc::CLOSE_RANGE_CLOEXEC,
                        ) < 0
                    {
                        for &fd in &opened {
                            if libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) < 0 {
                                return Err(io::Error::last_os_error());
                            }
                        }
                    }
                    for &fd in &pass {
                        if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                            return Err(io::Error::last_os_error());
                        }
                    }
                    options.apply()
                });
            }
            match command.spawn() {
                Ok(child) => {
                    // Dropping Child doesn't reap on Unix. waitpid below owns
                    // that obligation, including when Popen.__del__ polls it.
                    let pid = child.id() as i32;
                    self.children.insert(pid);
                    return Ok(V::int(pid.into()));
                }
                Err(e) => {
                    let missing = matches!(e.raw_os_error(), Some(libc::ENOENT | libc::ENOTDIR));
                    let ex = descriptors::path_error(e, std::path::Path::new(&argv[0]));
                    if !missing && first_error.is_none() {
                        first_error = Some(ex.clone());
                    }
                    last_error = Some(ex);
                }
            }
        }
        Err(first_error
            .or(last_error)
            .unwrap_or_else(|| io_code(libc::ENOENT)))
    }
    // The pidfd fallback needs one blocking kernel wait per child. Only
    // an integer PID and an owned socket cross the thread boundary. Reaping
    // belongs to the event loop so the PID stays reserved until publication.
    pub(super) fn watch_child_exit(&mut self, args: &[V], kw: &Kw) -> Py {
        use std::os::fd::OwnedFd;
        use std::os::unix::net::UnixStream;
        no_kw("_child_exit_fd", kw)?;
        arity("_child_exit_fd", args, 1, 1)?;
        let pid = self.process_int(&args[0])?;
        if pid <= 0 || !self.children.contains(&pid) {
            return Err(io_code(libc::ECHILD));
        }
        let (reader, writer) = UnixStream::pair().map_err(os_error)?;
        std::thread::Builder::new()
            .name(format!("pyaot-wait-{pid}"))
            .spawn(move || {
                loop {
                    // SAFETY: waitid initializes the local record. WNOWAIT
                    // never consumes status, including on early child exit.
                    let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::uninit();
                    let rc = unsafe {
                        libc::waitid(
                            libc::P_PID,
                            pid as libc::id_t,
                            info.as_mut_ptr(),
                            libc::WEXITED | libc::WNOWAIT,
                        )
                    };
                    if rc == 0 || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                        break;
                    }
                }
                // EOF wakes the selector even if waitid is unavailable. The
                // loop verifies actual exit with WNOHANG before notifying.
                drop(writer);
            })
            .map_err(os_error)?;
        Ok(V::int(
            self.remember_file(OwnedFd::from(reader).into()).into(),
        ))
    }
    pub(super) fn child_operation(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        if n == "pidfd_open" {
            arity(n, args, 1, 2)?;
            let pid = self.process_int(&args[0])?;
            let flags = args
                .get(1)
                .map(|x| self.process_int(x))
                .transpose()?
                .unwrap_or(0);
            let file = open_pidfd(pid, flags)?;
            return Ok(V::int(self.remember_file(file).into()));
        }
        let count = if matches!(n, "kill") { 2 } else { 1 };
        arity(n, args, count, count)?;
        let v = self.process_int(&args[0])?;
        match n {
            "kill" => {
                let sig = self.process_int(&args[1])?;
                self.audit("os.kill", args)?;
                // The audit hook can itself reap a child. Validate after it returns.
                if v != std::process::id() as i32 && !self.children.contains(&v) {
                    self.lineage.signal_relative(v, sig)?;
                // SAFETY: this branch targets only this process and unreaped direct children.
                } else if unsafe { libc::kill(v, sig) } < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                self.check_signals()?;
                ok()
            }
            "WIFSTOPPED" => Ok(V::bool(libc::WIFSTOPPED(v))),
            "WSTOPSIG" => Ok(V::int(libc::WSTOPSIG(v).into())),
            "WIFEXITED" => Ok(V::bool(libc::WIFEXITED(v))),
            "WEXITSTATUS" => Ok(V::int(libc::WEXITSTATUS(v).into())),
            "WIFSIGNALED" => Ok(V::bool(libc::WIFSIGNALED(v))),
            "WIFCONTINUED" => Ok(V::bool(libc::WIFCONTINUED(v))),
            "WTERMSIG" => Ok(V::int(libc::WTERMSIG(v).into())),
            "WCOREDUMP" => Ok(V::bool(libc::WCOREDUMP(v))),
            "waitstatus_to_exitcode" if libc::WIFEXITED(v) => {
                Ok(V::int(libc::WEXITSTATUS(v).into()))
            }
            "waitstatus_to_exitcode" if libc::WIFSIGNALED(v) => {
                Ok(V::int(-i64::from(libc::WTERMSIG(v))))
            }
            _ => Err(value_error("invalid exit status")),
        }
    }
}
