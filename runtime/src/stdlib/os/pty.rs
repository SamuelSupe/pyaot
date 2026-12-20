//! POSIX master/slave terminal creation and foreground process groups.
use super::*;
use std::{
    fs::File,
    io,
    os::fd::{FromRawFd, IntoRawFd},
};

pub(super) const NAMES: &str =
    "tcgetpgrp tcsetpgrp getlogin posix_openpt grantpt unlockpt ptsname login_tty";

pub(super) fn init(attrs: &V) {
    export(attrs, "os", NAMES)
}

unsafe extern "C" {
    fn getlogin_r(buf: *mut libc::c_char, len: usize) -> i32;
}

impl Vm {
    pub(super) fn pty_operation(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        let count = match n {
            "getlogin" => 0,
            "tcsetpgrp" => 2,
            _ => 1,
        };
        arity(n, args, count, count)?;
        if n == "login_tty" {
            let fd = self.fd_from(&args[0])?;
            let handle = self.file_handle(fd)?;
            let slave = handle.borrow_mut().take().unwrap().into_raw_fd();
            // SAFETY: login_tty takes ownership on success. A failed ioctl
            // leaves the descriptor open and the caller still owns it.
            if unsafe { libc::login_tty(slave) } < 0 {
                let error = io::Error::last_os_error();
                handle
                    .borrow_mut()
                    .replace(unsafe { File::from_raw_fd(slave) });
                return Err(os_error(error));
            }
            self.descriptors.remove(&fd);
            for stream in 0..=2 {
                self.descriptors.remove(&stream);
            }
            return ok();
        }
        if n == "posix_openpt" {
            let flags =
                i32::try_from(self.index(&args[0])?).map_err(|_| overflow("flags out of range"))?;
            // SAFETY: posix_openpt returns a fresh owned descriptor on success.
            let raw = unsafe { libc::posix_openpt(flags | libc::O_CLOEXEC) };
            if raw < 0 {
                return Err(os_error(io::Error::last_os_error()));
            }
            return Ok(V::int(
                self.remember_file(unsafe { File::from_raw_fd(raw) }).into(),
            ));
        }
        let fd = args.first().map(|v| self.fildes(v)).transpose()?;
        let group = if n == "tcsetpgrp" {
            i32::try_from(self.index(&args[1])?)
                .map_err(|_| overflow("process group out of range"))?
        } else {
            0
        };
        let raw = fd.map(|id| self.raw_descriptor(id)).transpose()?;
        if matches!(n, "ptsname" | "getlogin") {
            let mut buf = vec![0u8; 1024];
            loop {
                // SAFETY: both functions write at most buf.len() bytes.
                let rc = unsafe {
                    match raw {
                        Some(fd) => libc::ptsname_r(fd, buf.as_mut_ptr().cast(), buf.len()),
                        None => getlogin_r(buf.as_mut_ptr().cast(), buf.len()),
                    }
                };
                if rc == libc::ERANGE && buf.len() < 65536 {
                    buf.resize(buf.len() * 2, 0);
                    continue;
                }
                if rc != 0 {
                    return Err(os_error(io::Error::from_raw_os_error(rc)));
                }
                return Ok(V::str(codec::os_decode(
                    buf.split(|b| *b == 0).next().unwrap_or_default(),
                )));
            }
        }
        let raw = raw.unwrap();
        // SAFETY: raw belongs to the active descriptor table and these
        // operations don't close the descriptor or take any pointers.
        let rc = unsafe {
            match n {
                "grantpt" => libc::grantpt(raw),
                "unlockpt" => libc::unlockpt(raw),
                "tcsetpgrp" => libc::tcsetpgrp(raw, group),
                _ => libc::tcgetpgrp(raw),
            }
        };
        if rc < 0 {
            return Err(os_error(io::Error::last_os_error()));
        }
        if n == "tcgetpgrp" {
            Ok(V::int(rc.into()))
        } else {
            ok()
        }
    }
}
