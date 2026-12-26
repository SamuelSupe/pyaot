//! A fork that resumes application code is possible only with no other
//! threads. Subprocess creation has a separate async-signal-safe exec path.
use super::*;
use std::{
    fs::File,
    io,
    os::fd::{AsRawFd, FromRawFd},
    ptr,
    time::{Duration, Instant},
};

pub(super) fn init(attrs: &V) {
    export(attrs, "os", "register_at_fork fork forkpty");
}

const HOOKS: [&str; 3] = ["before", "after_in_parent", "after_in_child"];

impl Vm {
    fn register_fork_hooks(&mut self, args: &[V], kw: &Kw) -> Py {
        arity("register_at_fork", args, 0, 0)?;
        keywords("register_at_fork", kw, &HOOKS)?;
        if kw.is_empty() {
            return Err(ty("At least one argument is required."));
        }
        // Validate all fields before mutating any of the three queues.
        for key in HOOKS {
            if let Some(f) = kw.get(key)
                && !self.is_callable(f)?
            {
                return Err(ty(format!(
                    "'{key}' must be callable, not {}",
                    f.type_name()
                )));
            }
        }
        for (hooks, key) in self.fork_hooks.iter_mut().zip(HOOKS) {
            if let Some(f) = kw.get(key) {
                hooks.push(f.clone())
            }
        }
        ok()
    }
    fn run_fork_hooks(&mut self, phase: usize) {
        let mut hooks = self.fork_hooks[phase].clone();
        if phase == 0 {
            hooks.reverse()
        }
        for callback in hooks {
            if let Err(e) = self.call0(&callback) {
                if e.is_unsupported() {
                    if self.unsupported.is_none() {
                        self.unsupported = e
                    }
                } else {
                    self.unraisable("Exception ignored in fork callback", &e, &callback);
                }
            }
        }
    }
    pub(super) fn fork_operation(&mut self, name: &str, args: &[V], kw: &Kw) -> Py {
        if name == "register_at_fork" {
            return self.register_fork_hooks(args, kw);
        }
        no_kw(name, kw)?;
        arity(name, args, 0, 0)?;
        self.audit(&format!("os.{name}"), &[])?;
        self.fork_python(name == "forkpty")
    }

    // Only for children which resume compiled application code. An active
    // worker pool prevents a fork even when a pre-exec callback is requested.
    pub(in crate::stdlib) fn fork_python(&mut self, pty: bool) -> Py {
        self.run_fork_hooks(0);
        let owner = std::process::id() as i32;
        let result = if self.unsupported.is_none() {
            single_thread_fork(self, pty).map_err(os_error)
        } else {
            Err(self.unsupported.clone())
        };
        let child = matches!(result, Ok((0, _)));
        let output = result.map(|(pid, master)| {
            if child {
                // The parent's other children are siblings here. They must
                // not remain valid targets of the child-process APIs.
                self.children.clear();
                self.lineage.after_fork(owner);
                self.uuid_clock.after_fork();
                self.scheduler = Default::default();
                if pty {
                    // The slave now occupies 0..2. Discard cached duplicates
                    // of the parent's endpoints before calling user hooks.
                    for fd in 0..=2 {
                        self.descriptors.remove(&fd);
                    }
                }
            }
            if !child {
                self.children.insert(pid);
            }
            if !pty {
                return V::int(pid.into());
            }
            if let Some(file) = master {
                V::tuple(vec![
                    V::int(pid.into()),
                    V::int(self.remember_file(file).into()),
                ])
            } else {
                V::tuple(vec![V::int(0), V::int(-1)])
            }
        });
        self.run_fork_hooks(if child { 2 } else { 1 });
        output
    }
}

fn only_task() -> io::Result<bool> {
    let mut tasks = std::fs::read_dir("/proc/self/task")?;
    Ok(tasks.next().transpose()?.is_some() && tasks.next().transpose()?.is_none())
}

fn wait_for_fork(mut ready: impl FnMut() -> io::Result<bool>) -> io::Result<()> {
    if ready()? {
        return Ok(());
    }
    let deadline = Instant::now() + Duration::from_millis(100);
    loop {
        std::thread::sleep(Duration::from_millis(1));
        if ready()? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(io::Error::from_raw_os_error(libc::EAGAIN));
        }
    }
}

fn single_thread_fork(vm: &mut Vm, pty: bool) -> io::Result<(i32, Option<File>)> {
    // Only the VM thread can start workers. No callback may run between
    // these checks and fork. Linux can list a joined worker after clearing
    // its TID. A slow join must not consume the retry window for procfs.
    wait_for_fork(|| vm.io_workers.prepare_fork())?;
    wait_for_fork(only_task)?;
    let pair = if pty { Some(open_pair()?) } else { None };
    let mask = signals::block_for_launcher();
    // SAFETY: only the sole application thread resumes in each process.
    let pid = unsafe { libc::fork() };
    let error = (pid < 0).then(io::Error::last_os_error);
    if pid == 0 {
        signals::after_fork()
    }
    // SAFETY: restore our exact pre-fork mask on success and failure.
    unsafe {
        libc::pthread_sigmask(libc::SIG_SETMASK, &mask, ptr::null_mut());
    }
    if let Some(error) = error {
        return Err(error);
    }
    let Some((master, slave)) = pair else {
        return Ok((pid, None));
    };
    if pid != 0 {
        return Ok((pid, Some(master)));
    }
    drop(master);
    // SAFETY: login_tty installs the slave on 0..2, closing the original.
    // Transfer ownership even when the slave was itself a standard fd.
    use std::os::fd::IntoRawFd;
    if unsafe { libc::login_tty(slave.into_raw_fd()) } < 0 {
        unsafe { libc::_exit(1) }
    }
    Ok((pid, None))
}

pub(super) fn open_pair() -> io::Result<(File, File)> {
    let (mut master, mut slave) = (-1, -1);
    // SAFETY: openpty initializes both descriptors on success. Both are
    // owned before any fallible setup so a failure cannot leak an endpoint.
    unsafe {
        if libc::openpty(
            &mut master,
            &mut slave,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
        ) < 0
        {
            return Err(io::Error::last_os_error());
        }
        let pair = (File::from_raw_fd(master), File::from_raw_fd(slave));
        for file in [&pair.0, &pair.1] {
            if libc::fcntl(file.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(pair)
    }
}
