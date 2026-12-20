//! execv/execve and the child side of the legacy spawn* family. All paths
//! and C arrays are materialized before fork. The spawn path never resumes
//! application frames in the child.
use super::*;
use descriptors::{c_path, filename_error};
use std::io;
pub(super) const NAMES: &str = "execv execve _exit _spawn_exec";
pub(super) fn init(attrs: &V) {
    export(attrs, "os", NAMES);
}

impl Vm {
    pub(super) fn exec_operation(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        if n == "_exit" {
            no_kw(n, kw)?;
            arity(n, args, 1, 1)?;
            let status = self.process_int(&args[0])?;
            // SAFETY: _exit terminates immediately without running destructors.
            unsafe { libc::_exit(status) }
        }
        let none = V::NONE;
        let (file, argv, env) = if n == "execve" {
            let [path, argv, env] = named(n, args, kw, ["path", "argv", "env"], 3)?;
            let env = env.unwrap();
            if env.is_none() {
                return Err(ty("execve: environment must be a mapping object"));
            }
            (path.unwrap(), argv.unwrap(), env)
        } else {
            no_kw(n, kw)?;
            let count = if n == "execv" { 2 } else { 3 };
            arity(n, args, count, count + usize::from(n == "_spawn_exec"))?;
            (&args[0], &args[1], args.get(2).unwrap_or(&none))
        };
        let arguments = self.exec_argv(n, argv)?;
        let environ = self.spawn_env(env)?;
        let ap = spawn::pointers(&arguments);
        let ep = spawn::pointers(&environ);
        let ap = ap.as_ptr().cast::<*const libc::c_char>();
        let ep = ep.as_ptr().cast::<*const libc::c_char>();
        if n == "_spawn_exec" {
            let candidates = self
                .collect_iter(file)?
                .iter()
                .map(|item| c_path(&self.path(item)?))
                .collect::<Py<Vec<_>>>()?;
            self.audit("os.fork", &[])?;
            let terminal = match args.get(3) {
                Some(fd) if !fd.is_none() => {
                    let fd = self.fd_from(fd)?;
                    Some(self.raw_descriptor(fd)?)
                }
                _ => None,
            };
            // SAFETY: the child must not enter Rust allocation, callbacks or
            // managed frames. Configure the PTY with Linux syscalls and exec
            // using only the arrays and descriptors validated in the parent.
            let pid = unsafe { libc::fork() };
            if pid < 0 {
                return Err(os_error(io::Error::last_os_error()));
            }
            if pid == 0 {
                unsafe {
                    if let Some(slave) = terminal {
                        if libc::setsid() < 0
                            || libc::syscall(libc::SYS_ioctl, slave, libc::TIOCSCTTY, 0) < 0
                        {
                            libc::_exit(127)
                        }
                        for dest in 0..3 {
                            if dest == slave {
                                if libc::fcntl(slave, libc::F_SETFD, 0) < 0 {
                                    libc::_exit(127)
                                }
                            } else if libc::dup2(slave, dest) < 0 {
                                libc::_exit(127)
                            }
                        }
                        if slave > 2 {
                            libc::close(slave);
                        }
                    }
                    for path in &candidates {
                        libc::execve(path.as_ptr(), ap, ep);
                    }
                    libc::_exit(127)
                }
            }
            self.children.insert(pid);
            return Ok(V::int(pid.into()));
        }
        let (filename, path) = if n == "execve" && file.storage().is_int() {
            (file.clone(), None)
        } else {
            let (filename, path) = self.path_argument(file)?;
            (filename, Some(c_path(&path)?))
        };
        self.audit("os.exec", &[filename.clone(), argv.clone(), env.clone()])?;
        // SAFETY: both pointer arrays are terminated and reference live,
        // NUL-free C strings. Validate the guest fd after the audit hook.
        if let Some(path) = path {
            if n == "execv" {
                unsafe {
                    libc::execv(path.as_ptr(), ap);
                }
            } else {
                unsafe {
                    libc::execve(path.as_ptr(), ap, ep);
                }
            }
        } else {
            let fd = self.fd_from(&filename)?;
            let raw = self.raw_descriptor(fd)?;
            unsafe {
                libc::fexecve(raw, ap, ep);
            }
        }
        let e = io::Error::last_os_error();
        Err(if n == "execv" {
            os_error(e)
        } else {
            filename_error(e, &filename)
        })
    }
}
