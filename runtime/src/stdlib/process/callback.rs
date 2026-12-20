//! A preexec_fn is compiled user code. Running it in Command::pre_exec
//! would violate that API's async-signal-safety contract. Only this path
//! resumes the VM, after a checked single-thread fork with fork hooks.
use super::*;
use std::{ffi::CString, fs::File, io::Write, path::PathBuf, ptr};

#[derive(Clone)]
pub(super) struct ChildOptions {
    pub restore: bool,
    pub session: bool,
    pub pgid: i32,
    pub mask: i32,
    pub gid: Option<u32>,
    pub uid: Option<u32>,
    pub groups: Option<Vec<u32>>,
}

impl ChildOptions {
    // Shared with Command::pre_exec. No allocations or callbacks here.
    pub(super) fn apply(&self) -> io::Result<()> {
        // SAFETY: invoked in the child only. The group slice remains
        // initialized until setgroups returns.
        unsafe {
            if self.mask >= 0 {
                libc::umask(self.mask as libc::mode_t);
            }
            if self.restore {
                for signum in [libc::SIGPIPE, libc::SIGXFSZ] {
                    libc::signal(signum, libc::SIG_DFL);
                }
            }
            if self.session && libc::setsid() < 0 {
                return Err(io::Error::last_os_error());
            }
            if self.pgid >= 0 && libc::setpgid(0, self.pgid) < 0 {
                return Err(io::Error::last_os_error());
            }
            if let Some(g) = &self.groups
                && libc::setgroups(g.len(), g.as_ptr()) < 0
            {
                return Err(io::Error::last_os_error());
            }
            if let Some(gid) = self.gid
                && libc::setregid(gid, gid) < 0
            {
                return Err(io::Error::last_os_error());
            }
            if let Some(uid) = self.uid
                && libc::setreuid(uid, uid) < 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}

pub(super) struct Request<'a> {
    pub argv: Vec<OsString>,
    pub programs: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub environ: Option<Vec<(OsString, OsString)>>,
    pub options: ChildOptions,
    pub close: bool,
    pub pass: Vec<i32>,
    pub report: i32,
    pub streams: [&'a V; 3],
    pub parent_fds: [&'a V; 4],
}

fn cstring(value: &OsStr) -> Py<CString> {
    CString::new(value.as_bytes()).map_err(|_| value_error("embedded null byte"))
}

fn pointers(strings: &[CString]) -> Vec<*const libc::c_char> {
    strings
        .iter()
        .map(|s| s.as_ptr())
        .chain([ptr::null()])
        .collect()
}

fn flags(fd: i32, cloexec: bool) -> io::Result<()> {
    // SAFETY: F_SETFD takes an integer, no borrowed pointers.
    if unsafe {
        libc::fcntl(
            fd,
            libc::F_SETFD,
            if cloexec { libc::FD_CLOEXEC } else { 0 },
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

// No code in the forked child may fall back into the caller of Popen.
// The parent parses this pipe in subprocess._execute_child and reaps us.
fn fail(pipe: &mut File, error: Option<io::Error>, stage: &str) -> ! {
    if let Some(e) = error {
        let _ = write!(
            pipe,
            "OSError:{:x}:{stage}",
            e.raw_os_error().unwrap_or(libc::EIO)
        );
    } else {
        let _ = pipe.write_all(b"SubprocessError:0:Exception occurred in preexec_fn.");
    }
    // SAFETY: no destructors or inherited buffered output may run.
    unsafe { libc::_exit(255) }
}

fn protect_descriptors(pass: &[i32]) -> io::Result<()> {
    // A callback may have opened inheritable files, including files
    // outside the VM table. Protect those too, including on old kernels.
    // SAFETY: CLOEXEC changes flags, it never invalidates a live File.
    if unsafe {
        libc::syscall(
            libc::SYS_close_range,
            3u32,
            u32::MAX,
            libc::CLOSE_RANGE_CLOEXEC,
        )
    } < 0
    {
        for entry in std::fs::read_dir("/proc/self/fd")? {
            let name = entry?.file_name();
            if let Some(fd) = name.to_str().and_then(|s| s.parse::<i32>().ok())
                && fd >= 3
            {
                flags(fd, true)?;
            }
        }
    }
    for &fd in pass {
        flags(fd, false)?;
    }
    Ok(())
}

impl Request<'_> {
    pub(super) fn spawn(self, vm: &mut Vm, callback: &V) -> Py {
        if self.report < 3 {
            return Err(value_error("errpipe_write must be >= 3"));
        }
        // Keep a private, close-on-exec error writer across user callbacks.
        let mut pipe = vm
            .file_handle(self.report)?
            .borrow()
            .as_ref()
            .unwrap()
            .try_clone()
            .map_err(os_error)?;
        let mut parents = Vec::new();
        for endpoint in self.parent_fds {
            let fd = vm.fd_from(endpoint)?;
            if fd >= 0 {
                vm.file_handle(fd)?;
                parents.push(fd);
            }
        }
        let mut streams = Vec::new();
        for (to, endpoint) in self.streams.into_iter().enumerate() {
            let fd = vm.fd_from(endpoint)?;
            if fd < 0 {
                continue;
            }
            let handle = vm.file_handle(fd)?;
            let duplicate = handle
                .borrow()
                .as_ref()
                .unwrap()
                .try_clone()
                .map_err(os_error)?;
            streams.push((to as i32, duplicate));
        }
        let args = self
            .argv
            .iter()
            .map(|value| cstring(value))
            .collect::<Py<Vec<_>>>()?;
        let argv = pointers(&args);
        let programs = self
            .programs
            .iter()
            .map(|value| cstring(value))
            .collect::<Py<Vec<_>>>()?;
        let env = self
            .environ
            .map(|items| {
                items
                    .into_iter()
                    .map(|(mut key, value)| {
                        key.push("=");
                        key.push(value);
                        cstring(&key)
                    })
                    .collect::<Py<Vec<_>>>()
            })
            .transpose()?;
        let envp = env.as_deref().map(pointers);
        let pid = vm.fork_python(false)?;
        if pid.small() != Some(0) {
            return Ok(pid);
        }
        gc::set_automatic(false);
        for fd in parents {
            if let Some(file) = vm.descriptors.remove(&fd) {
                file.borrow_mut().take();
            }
        }
        for (to, duplicate) in streams {
            // SAFETY: the copy was made before replacing any standard
            // descriptor. Cached File handles for 0..2 are owned mirrors.
            if unsafe { libc::dup2(duplicate.as_raw_fd(), to) } < 0 {
                fail(&mut pipe, Some(io::Error::last_os_error()), "noexec")
            }
            if let Some(old) = vm.descriptors.remove(&to) {
                old.borrow_mut().take();
            }
        }
        for &fd in &self.pass {
            if let Err(e) = flags(fd, false) {
                fail(&mut pipe, Some(e), "noexec")
            }
        }
        if let Some(path) = self.cwd
            && let Err(e) = std::env::set_current_dir(path)
        {
            fail(&mut pipe, Some(e), "noexec:chdir")
        }
        if let Err(e) = self.options.apply() {
            fail(&mut pipe, Some(e), "noexec")
        }
        if vm.call0(callback).is_err() || !vm.unsupported.is_none() {
            fail(&mut pipe, None, "")
        }
        if self.close
            && let Err(e) = protect_descriptors(&self.pass)
        {
            fail(&mut pipe, Some(e), "noexec")
        }
        let mut error = None;
        let mut last = io::Error::from_raw_os_error(libc::ENOENT);
        for path in &programs {
            // SAFETY: all strings are owned by args/env/programs until
            // this diverging path exits. Both pointer lists end in NULL.
            unsafe {
                if let Some(envp) = &envp {
                    libc::execve(path.as_ptr(), argv.as_ptr(), envp.as_ptr());
                } else {
                    libc::execv(path.as_ptr(), argv.as_ptr());
                }
            }
            last = io::Error::last_os_error();
            if error.is_none() && !matches!(last.raw_os_error(), Some(libc::ENOENT | libc::ENOTDIR))
            {
                error = last.raw_os_error().map(io::Error::from_raw_os_error);
            }
        }
        fail(&mut pipe, Some(error.unwrap_or(last)), "")
    }
}
