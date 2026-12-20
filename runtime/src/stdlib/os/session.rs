//! POSIX command status, process groups and sessions.
use super::*;
use std::{ffi::CStr, io};

pub(super) const NAMES: &str = "system setsid setpgrp setpgid nice ctermid abort";

pub(super) fn init(attrs: &V) {
    export(attrs, "os", NAMES);
    attrs.put("EX_OK", V::int(0));
    // Linux sysexits.h assigns consecutive statuses from EX_USAGE to EX_CONFIG.
    for (code, name) in (64..).zip([
        "EX_USAGE",
        "EX_DATAERR",
        "EX_NOINPUT",
        "EX_NOUSER",
        "EX_NOHOST",
        "EX_UNAVAILABLE",
        "EX_SOFTWARE",
        "EX_OSERR",
        "EX_OSFILE",
        "EX_CANTCREAT",
        "EX_IOERR",
        "EX_TEMPFAIL",
        "EX_PROTOCOL",
        "EX_NOPERM",
        "EX_CONFIG",
    ]) {
        attrs.put(name, V::int(code));
    }
    macro_rules! flags {
        ($($key:ident),* $(,)?) => {$(attrs.put(stringify!($key), V::int(i64::from(libc::$key)));)*}
    }
    flags!(
        CLONE_FILES,
        CLONE_FS,
        CLONE_NEWCGROUP,
        CLONE_NEWIPC,
        CLONE_NEWNET,
        CLONE_NEWNS,
        CLONE_NEWPID,
        CLONE_NEWTIME,
        CLONE_NEWUSER,
        CLONE_NEWUTS,
        CLONE_SIGHAND,
        CLONE_SYSVSEM,
        CLONE_THREAD,
        CLONE_VM,
        O_ASYNC,
        O_FSYNC,
        O_RSYNC,
        TMP_MAX,
    );
    attrs.put("PIDFD_NONBLOCK", V::int(libc::O_NONBLOCK.into()));
    attrs.put("NGROUPS_MAX", V::int(65536));
}

impl Vm {
    pub(super) fn session_call(&mut self, name: &str, args: &[V], kw: &Kw) -> Py {
        if name == "system" {
            let [command] = named(name, args, kw, ["command"], 1)?;
            let cmd = descriptors::c_path(&self.path(command.unwrap())?)?;
            self.audit("os.system", &[V::bytes(cmd.as_bytes().to_vec())])?;
            // SAFETY: cmd owns the NUL-terminated bytes for the duration of
            // system(). Its raw wait status (including -1) is the public result.
            let status = unsafe { libc::system(cmd.as_ptr()) };
            self.check_signals()?;
            return Ok(V::int(status.into()));
        }
        no_kw(name, kw)?;
        let count = match name {
            "setpgid" => 2,
            "nice" => 1,
            _ => 0,
        };
        arity(name, args, count, count)?;
        match name {
            "abort" => std::process::abort(),
            "ctermid" => {
                // SAFETY: glibc returns a static NUL-terminated path for NULL.
                let path = unsafe { libc::ctermid(std::ptr::null_mut()) };
                if path.is_null() {
                    return Err(os_error(io::Error::last_os_error()));
                }
                let bytes = unsafe { CStr::from_ptr(path) }.to_bytes();
                Ok(V::str(codec::os_decode(bytes)))
            }
            "nice" => {
                let increment = self.process_int(&args[0])?;
                // SAFETY: errno is thread-local. -1 is a valid nice value.
                let value = unsafe {
                    *libc::__errno_location() = 0;
                    libc::nice(increment)
                };
                if value == -1 {
                    let error = io::Error::last_os_error();
                    if error.raw_os_error() != Some(0) {
                        return Err(os_error(error));
                    }
                }
                Ok(V::int(value.into()))
            }
            _ => {
                // SAFETY: scalar arguments, with permission and session checks
                // performed by the kernel. setpgrp() is setpgid(0, 0) on Linux.
                let status = match name {
                    "setsid" => unsafe { libc::setsid() },
                    "setpgrp" => unsafe { libc::setpgid(0, 0) },
                    "setpgid" => {
                        let pid = self.process_int(&args[0])?;
                        let group = self.process_int(&args[1])?;
                        unsafe { libc::setpgid(pid, group) }
                    }
                    _ => unreachable!(),
                };
                if status < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                ok()
            }
        }
    }
}
