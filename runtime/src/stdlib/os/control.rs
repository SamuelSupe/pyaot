//! File controls for Linux x86-64 and AArch64. Keep scalar operations and
//! commands accepting a kernel record separate. A number supplied by program
//! code must never be treated as a pointer to the native process's memory.
use super::*;
use std::{
    fs::File,
    io,
    os::fd::{AsRawFd, FromRawFd},
};

// Linux asm-generic values shared by the two LP64 targets.
const SETSIG: i32 = 10;
const GETSIG: i32 = 11;
const DUPFD_QUERY: i32 = 1027;
const GET_RW_HINT: i32 = 1035;
const SET_RW_HINT: i32 = 1036;
const GET_FILE_RW_HINT: i32 = 1037;
const SET_FILE_RW_HINT: i32 = 1038;
const SETOWN_EX: i32 = 15;
const GETOWN_EX: i32 = 16;

pub(super) fn init(attrs: &V) {
    export(attrs, "os", "_fcntl");
    let flags = V::dict();
    macro_rules! constants{
        ($($name:ident),* $(,)?)=>{$(flags.put(stringify!($name),V::int(libc::$name as i64));)*}
    }
    constants!(
        F_DUPFD,
        F_DUPFD_CLOEXEC,
        F_GETFD,
        F_SETFD,
        FD_CLOEXEC,
        F_GETFL,
        F_SETFL,
        F_GETOWN,
        F_SETOWN,
        F_GETLK,
        F_SETLK,
        F_SETLKW,
        F_RDLCK,
        F_WRLCK,
        F_UNLCK,
        F_OFD_SETLK,
        F_OFD_SETLKW,
        F_OFD_GETLK,
        F_GETPIPE_SZ,
        F_SETPIPE_SZ,
        F_GET_SEALS,
        F_ADD_SEALS,
        F_SEAL_SEAL,
        F_SEAL_WRITE,
        F_SEAL_GROW,
        F_SEAL_SHRINK,
        LOCK_EX,
        LOCK_SH,
        LOCK_UN,
        LOCK_NB,
        FICLONE,
        FICLONERANGE,
        F_GETLEASE,
        F_SETLEASE,
        F_SEAL_FUTURE_WRITE,
        F_NOTIFY
    );
    for (name, number) in [
        ("F_SETOWN_EX", SETOWN_EX as i64),
        ("F_DUPFD_QUERY", DUPFD_QUERY as i64),
        ("F_GETSIG", GETSIG as i64),
        ("F_SETSIG", SETSIG as i64),
        ("F_GET_RW_HINT", GET_RW_HINT as i64),
        ("F_SET_RW_HINT", SET_RW_HINT as i64),
        ("F_GET_FILE_RW_HINT", GET_FILE_RW_HINT as i64),
        ("F_SET_FILE_RW_HINT", SET_FILE_RW_HINT as i64),
        ("F_GETLK64", libc::F_GETLK as i64),
        ("F_SETLK64", libc::F_SETLK as i64),
        ("F_SETLKW64", libc::F_SETLKW as i64),
        ("FASYNC", libc::O_ASYNC as i64),
        ("F_EXLCK", 4),
        ("F_SHLCK", 8),
        ("LOCK_MAND", 32),
        ("LOCK_READ", 64),
        ("LOCK_WRITE", 128),
        ("LOCK_RW", 192),
        ("RWH_WRITE_LIFE_NOT_SET", 0),
        ("RWH_WRITE_LIFE_NONE", 1),
        ("RWH_WRITE_LIFE_SHORT", 2),
        ("RWH_WRITE_LIFE_MEDIUM", 3),
        ("RWH_WRITE_LIFE_LONG", 4),
        ("RWH_WRITE_LIFE_EXTREME", 5),
        ("F_GETOWN_EX", GETOWN_EX as i64),
        ("F_OWNER_TID", 0),
        ("F_OWNER_PID", 1),
        ("F_OWNER_PGRP", 2),
        ("DN_ACCESS", 1),
        ("DN_MODIFY", 2),
        ("DN_CREATE", 4),
        ("DN_DELETE", 8),
        ("DN_RENAME", 16),
        ("DN_ATTRIB", 32),
        ("DN_MULTISHOT", 0x8000_0000),
    ] {
        flags.put(name, V::int(number));
    }
    attrs.put("_fcntl_constants", flags);
}

fn result(value: i32) -> Py<i32> {
    if value < 0 {
        Err(os_error(io::Error::last_os_error()))
    } else {
        Ok(value)
    }
}

fn mutable_record(data: &V) -> Py<(Vec<u8>, usize)> {
    if data.is_int() {
        return Err(os_error(io::Error::from_raw_os_error(libc::EFAULT)));
    }
    let mut buf = methods::binary::bytes_data(data)?;
    let len = buf.len();
    // Reserve and initialize at least the largest of our permitted layouts.
    buf.resize(
        len.max(std::mem::size_of::<libc::flock>())
            .max(std::mem::size_of::<libc::termios>()),
        0,
    );
    Ok((buf, len))
}

fn lock(fd: i32, command: i32, arg: &V) -> Py {
    let Some(Obj::Tuple(args)) = arg.obj() else {
        return Err(ty("expected lock arguments"));
    };
    let [length, start, whence] = args.as_slice() else {
        return Err(ty("invalid lock record"));
    };
    let kind = match command & !libc::LOCK_NB {
        libc::LOCK_EX => libc::F_WRLCK,
        libc::LOCK_SH => libc::F_RDLCK,
        libc::LOCK_UN => libc::F_UNLCK,
        _ => return Err(value_error("unrecognized lockf argument")),
    };
    let op = if command & libc::LOCK_NB != 0 {
        libc::F_SETLK
    } else {
        libc::F_SETLKW
    };
    let record = libc::flock {
        l_type: kind as _,
        l_whence: i16::try_from(whence.as_i64()?).map_err(|_| overflow("whence out of range"))?,
        l_start: start.as_i64()?,
        l_len: length.as_i64()?,
        l_pid: 0,
    };
    // SAFETY: both operations take a pointer to a fully initialized flock.
    result(unsafe { libc::fcntl(fd, op, &record) })?;
    ok()
}

fn ioctl(fd: i32, request: libc::c_ulong, data: &V) -> Py {
    if [
        libc::TIOCGWINSZ,
        libc::TIOCSWINSZ,
        libc::FIONREAD,
        libc::FIONBIO,
        libc::TIOCOUTQ,
        libc::TIOCGETD,
        libc::TIOCMGET,
        libc::TIOCMSET,
        libc::TIOCMBIC,
        libc::TIOCMBIS,
        libc::TIOCGSOFTCAR,
        libc::TIOCSSOFTCAR,
        libc::TIOCPKT,
        libc::FIOASYNC,
        libc::TCGETA,
        libc::TCSETA,
        libc::TCSETAW,
        libc::TCSETAF,
        libc::TIOCGPGRP,
        libc::TCGETS,
        libc::TCSETS,
        libc::TCSETSW,
        libc::TCSETSF,
    ]
    .contains(&request)
    {
        let (mut buf, len) = mutable_record(data)?;
        // SAFETY: these commands use a winsize, a single int, or a kernel
        // termios record. The initialized buffer covers every layout.
        let rc = result(unsafe { libc::ioctl(fd, request, buf.as_mut_ptr()) })?;
        buf.truncate(len);
        return Ok(V::tuple(vec![V::int(rc.into()), V::bytes(buf)]));
    }
    if ![
        libc::TCFLSH as _,
        libc::TCXONC as _,
        libc::TCSBRK as _,
        libc::TCSBRKP as _,
        libc::FIOCLEX,
        libc::FIONCLEX,
        libc::FICLONE,
        libc::TIOCEXCL,
        libc::TIOCNXCL,
    ]
    .contains(&request)
    {
        return Err(err("NotImplementedError", "ioctl request is not supported"));
    }
    // SAFETY: only scalar or argument-free requests reach this call.
    let rc = result(unsafe { libc::ioctl(fd, request, data.as_i64()? as libc::c_ulong) })?;
    Ok(V::int(rc.into()))
}

impl Vm {
    fn control_source_fd(&mut self, source: i64) -> Py<i32> {
        let id = i32::try_from(source).map_err(|_| overflow("file descriptor out of range"))?;
        let handle = self.file_handle(id)?;
        let guard = handle.borrow();
        Ok(guard
            .as_ref()
            .ok_or_else(|| os_error(io::Error::from_raw_os_error(libc::EBADF)))?
            .as_raw_fd())
    }

    fn clone_range(&mut self, fd: i32, data: &V) -> Py {
        // file_clone_range is an input-only Linux record. Translate the
        // source descriptor without exposing an internal duplicate on return.
        let (mut buf, len) = mutable_record(data)?;
        if len < 4 * size_of::<u64>() {
            return Err(os_error(io::Error::from_raw_os_error(libc::EINVAL)));
        }
        let original: [u8; 8] = buf[..8].try_into().unwrap();
        let src = self.control_source_fd(i64::from_ne_bytes(original))?;
        buf[..8].copy_from_slice(&i64::from(src).to_ne_bytes());
        // SAFETY: the buffer holds four initialized 64-bit fields and the
        // owned descriptors cannot be released during this synchronous call.
        let rc = result(unsafe { libc::ioctl(fd, libc::FICLONERANGE, buf.as_ptr()) })?;
        buf[..8].copy_from_slice(&original);
        buf.truncate(len);
        Ok(V::tuple(vec![V::int(rc.into()), V::bytes(buf)]))
    }

    pub(super) fn control_file(&mut self, args: &[V], kw: &Kw) -> Py {
        no_kw("_fcntl", kw)?;
        arity("_fcntl", args, 4, 4)?;
        let id = self.fd_from(&args[0])?;
        let handle = self.file_handle(id)?;
        let guard = handle.borrow();
        let fd = guard
            .as_ref()
            .ok_or_else(|| os_error(io::Error::from_raw_os_error(libc::EBADF)))?
            .as_raw_fd();
        let op = args[1].as_str()?;
        let code = args[2].as_i64()?;
        let data = &args[3];
        if op == "ioctl" {
            if code == libc::FICLONERANGE as i64 {
                return self.clone_range(fd, data);
            }
            if code == libc::FICLONE as i64 {
                let src = self.control_source_fd(data.as_i64()?)?;
                return ioctl(fd, libc::FICLONE, &V::int(src.into()));
            }
            return ioctl(fd, code as _, data);
        }
        let command = i32::try_from(code).map_err(|_| overflow("command out of range"))?;
        match op {
            "lockf" => return lock(fd, command, data),
            "flock" => {
                // SAFETY: the borrowed file remains alive for the operation.
                result(unsafe { libc::flock(fd, command) })?;
                return ok();
            }
            "fcntl" => {}
            _ => return Err(value_error("invalid file control operation")),
        }
        if matches!(
            command,
            libc::F_GETLK
                | libc::F_SETLK
                | libc::F_SETLKW
                | libc::F_OFD_GETLK
                | libc::F_OFD_SETLK
                | libc::F_OFD_SETLKW
                | GETOWN_EX
                | SETOWN_EX
                | GET_RW_HINT
                | SET_RW_HINT
                | GET_FILE_RW_HINT
                | SET_FILE_RW_HINT
        ) {
            let (mut buf, len) = mutable_record(data)?;
            // SAFETY: the selected ABI is flock, a pair of ints or a u64.
            result(unsafe { libc::fcntl(fd, command, buf.as_mut_ptr()) })?;
            buf.truncate(len);
            return Ok(V::bytes(buf));
        }
        if !matches!(
            command,
            libc::F_GETFD
                | libc::F_SETFD
                | libc::F_GETFL
                | libc::F_SETFL
                | libc::F_GETPIPE_SZ
                | libc::F_SETPIPE_SZ
                | libc::F_DUPFD
                | libc::F_DUPFD_CLOEXEC
                | libc::F_GET_SEALS
                | libc::F_ADD_SEALS
                | libc::F_GETOWN
                | libc::F_SETOWN
                | libc::F_NOTIFY
                | libc::F_GETLEASE
                | libc::F_SETLEASE
                | SETSIG
                | GETSIG
                | DUPFD_QUERY
        ) {
            return Err(err("NotImplementedError", "fcntl command is not supported"));
        }
        let scalar = if command == DUPFD_QUERY {
            i64::from(self.control_source_fd(data.as_i64()?)?)
        } else {
            data.as_i64()?
        };
        // SAFETY: scalar commands only. A successful duplication creates a
        // new descriptor whose ownership is immediately transferred to File.
        let number = unsafe { libc::fcntl(fd, command, scalar as libc::c_long) };
        if command == libc::F_GETOWN && number < -1 {
            return Ok(V::int(number.into()));
        }
        let number = result(number)?;
        if matches!(command, libc::F_DUPFD | libc::F_DUPFD_CLOEXEC) {
            self.remember_file(unsafe { File::from_raw_fd(number) });
        }
        Ok(V::int(number.into()))
    }
}
