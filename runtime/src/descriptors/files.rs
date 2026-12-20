//! Open files and numeric descriptors refer to the same close state, including
//! when a stream wraps an existing descriptor. No File is constructed from an
//! untrusted descriptor number supplied by the compiled program.
use super::*;
use std::io::{self, Seek, SeekFrom};
use std::os::fd::{AsFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

pub type Handle = Rc<RefCell<Option<File>>>;
pub struct ManagedFile {
    handle: Handle,
    pub id: i32,
    pub close: bool,
}
impl Drop for ManagedFile {
    fn drop(&mut self) {
        if self.close {
            self.handle.borrow_mut().take();
        }
    }
}
impl ManagedFile {
    fn with<T>(&self, op: impl FnOnce(&File) -> io::Result<T>) -> io::Result<T> {
        let guard = self.handle.borrow();
        let file = guard
            .as_ref()
            .ok_or_else(|| io::Error::from_raw_os_error(libc::EBADF))?;
        op(file)
    }
    pub fn set_len(&self, size: u64) -> io::Result<()> {
        self.with(|f| f.set_len(size))
    }
    pub fn seekable(&self) -> bool {
        self.with(|mut f| f.stream_position()).is_ok()
    }
}
impl Read for ManagedFile {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.with(|mut f| f.read(buffer))
    }
}
impl Write for ManagedFile {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.with(|mut f| f.write(buffer))
    }
    fn flush(&mut self) -> io::Result<()> {
        self.with(|mut f| f.flush())
    }
}
impl Seek for ManagedFile {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.with(|mut f| f.seek(position))
    }
}
impl AsRawFd for ManagedFile {
    fn as_raw_fd(&self) -> i32 {
        self.id
    }
}

pub fn filename_error(e: io::Error, filename: &V) -> V {
    let ex = os_error(e);
    ex.fault()
        .unwrap()
        .members()
        .put("filename", filename.clone());
    ex
}

pub fn path_error(e: io::Error, path: &Path) -> V {
    let ex = os_error(e);
    ex.fault().unwrap().members().put(
        "filename",
        V::str(codec::os_decode(path.as_os_str().as_bytes())),
    );
    ex
}

pub fn c_path(path: &Path) -> Py<std::ffi::CString> {
    std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| value_error("embedded null byte"))
}
impl Vm {
    pub fn remember_file(&mut self, file: File) -> i32 {
        let fd = file.as_raw_fd();
        self.descriptors
            .insert(fd, Rc::new(RefCell::new(Some(file))));
        fd
    }
    pub fn file_handle(&mut self, fd: i32) -> Py<Handle> {
        if (0..=2).contains(&fd) && !self.descriptors.contains_key(&fd) {
            let owned = match fd {
                0 => io::stdin().as_fd().try_clone_to_owned(),
                1 => io::stdout().as_fd().try_clone_to_owned(),
                _ => io::stderr().as_fd().try_clone_to_owned(),
            }
            .map_err(os_error)?;
            self.descriptors
                .insert(fd, Rc::new(RefCell::new(Some(File::from(owned)))));
        }
        self.descriptors
            .get(&fd)
            .filter(|handle| handle.borrow().is_some())
            .cloned()
            .ok_or_else(bad_fd)
    }
    pub fn fildes(&mut self, v: &V) -> Py<i32> {
        let fd = if v.storage().is_int() {
            self.fd_from(v)?
        } else {
            let f = self.get_attr(v, "fileno").map_err(|e| {
                if e.is_err("AttributeError") {
                    ty("argument must be an int, or have a fileno() method")
                } else {
                    e
                }
            })?;
            let number = self.call0(&f)?;
            if !number.storage().is_int() {
                return Err(ty("fileno() returned a non-integer"));
            }
            self.fd_from(&number)?
        };
        if fd < 0 {
            return Err(value_error(format!(
                "file descriptor cannot be a negative integer ({fd})"
            )));
        }
        Ok(fd)
    }
    pub fn fd_from(&mut self, v: &V) -> Py<i32> {
        if v.identical(&V::TRUE) || v.identical(&V::FALSE) {
            self.warn("RuntimeWarning", "bool is used as a file descriptor", 1)?;
        }
        i32::try_from(self.index(v)?).map_err(|_| overflow("file descriptor out of range"))
    }
    pub fn manage(&mut self, fd: i32, close: bool) -> Py<ManagedFile> {
        let handle = self.file_handle(fd)?;
        if handle
            .borrow()
            .as_ref()
            .unwrap()
            .metadata()
            .map_err(os_error)?
            .is_dir()
        {
            return Err(os_error(io::Error::from_raw_os_error(libc::EISDIR)));
        }
        Ok(ManagedFile {
            handle,
            id: fd,
            close,
        })
    }
    pub fn dir_fd(&mut self, value: Option<&V>) -> Py<i32> {
        let Some(arg) = value.filter(|v| !v.is_none()) else {
            return Ok(libc::AT_FDCWD);
        };
        if !arg.storage().is_int()
            && self
                .class_lookup(&self.type_of(arg)?, "__index__")
                .is_none()
        {
            return Err(ty(format!(
                "dir_fd should be integer or None, not {}",
                arg.type_name()
            )));
        }
        let fd = self.fd_from(arg)?;
        self.raw_descriptor(fd)
    }
    // Resolve after all user-controlled argument conversions have completed.
    // The VM owns this descriptor until control returns to application code.
    pub fn raw_descriptor(&mut self, fd: i32) -> Py<i32> {
        let file = self.file_handle(fd)?;
        Ok(file.borrow().as_ref().unwrap().as_raw_fd())
    }
    pub fn fd_open(&mut self, args: &[V], kw: &Kw) -> Py {
        if args.len() > 3 {
            return Err(ty("open() takes at most 3 positional arguments"));
        }
        let [p, flags, mode, dir] =
            named("open", args, kw, ["path", "flags", "mode", "dir_fd"], 2)?;
        let (filename, path) = self.path_argument(p.unwrap())?;
        let flags = i32::try_from(self.index(flags.unwrap())?)
            .map_err(|_| overflow("flags out of range"))?;
        let mode = mode.map(|v| self.index(v)).transpose()?.unwrap_or(0o777) as libc::mode_t;
        let base = self.dir_fd(dir)?;
        let name = c_path(&path)?;
        // SAFETY: the path is NUL terminated and alive for the call. The caller
        // owns a successful openat result and transfers it exactly once to File.
        let fd = unsafe { libc::openat(base, name.as_ptr(), flags | libc::O_CLOEXEC, mode) };
        if fd < 0 {
            return Err(filename_error(io::Error::last_os_error(), &filename));
        }
        let file = unsafe { File::from_raw_fd(fd) };
        Ok(V::int(self.remember_file(file).into()))
    }
    pub fn fd_extra(&mut self, n: &str, args: &[V]) -> Py {
        let count = match n {
            "lseek" | "pread" | "pwrite" => 3,
            "fsync" | "fdatasync" | "get_inheritable" => 1,
            _ => 2,
        };
        arity(n, args, count, count)?;
        let fd = self.fd_from(&args[0])?;
        let offset = if matches!(n, "lseek" | "pread" | "pwrite" | "ftruncate") {
            self.index(
                &args[if n == "lseek" || n == "ftruncate" {
                    1
                } else {
                    2
                }],
            )?
        } else {
            0
        };
        let arg = match n {
            "lseek" => self.index(&args[2])?,
            "fchmod" | "pread" => self.index(&args[1])?,
            "set_inheritable" => i64::from(self.truth(&args[1])?),
            _ => 0,
        };
        let handle = self.file_handle(fd)?;
        let mut guard = handle.borrow_mut();
        let file = guard.as_mut().unwrap();
        let raw = file.as_raw_fd();
        match n {
            "lseek" => {
                let whence = i32::try_from(arg).map_err(|_| overflow("whence out of range"))?;
                // SAFETY: raw is borrowed from a live file. No pointer arguments.
                let pos = unsafe { libc::lseek(raw, offset, whence) };
                if pos < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                Ok(V::int(pos))
            }
            "fsync" | "fdatasync" => {
                if n == "fsync" {
                    file.sync_all()
                } else {
                    file.sync_data()
                }
                .map_err(os_error)?;
                ok()
            }
            "ftruncate" => {
                if offset < 0 {
                    return Err(os_error(io::Error::from_raw_os_error(libc::EINVAL)));
                }
                file.set_len(offset as u64).map_err(os_error)?;
                ok()
            }
            "readinto" => {
                let count = args[1].writable_size()?;
                let mut buffer = vec![0; count.min(1 << 20)];
                let used = file.read(&mut buffer).map_err(os_error)?;
                args[1].write_buffer(0, &buffer[..used])?;
                Ok(V::int(used as i64))
            }
            "pread" | "pwrite" => {
                use std::os::unix::fs::FileExt;
                if offset < 0 || arg < 0 {
                    return Err(os_error(io::Error::from_raw_os_error(libc::EINVAL)));
                }
                if n == "pread" {
                    let mut buf = vec![0; arg.min(1 << 24) as usize];
                    let used = file.read_at(&mut buf, offset as u64).map_err(os_error)?;
                    buf.truncate(used);
                    Ok(V::bytes(buf))
                } else {
                    let data = methods::binary::bytes_data(&args[1])?;
                    Ok(V::int(
                        file.write_at(&data, offset as u64).map_err(os_error)? as i64,
                    ))
                }
            }
            "fchmod" => {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(std::fs::Permissions::from_mode(arg as u32))
                    .map_err(os_error)?;
                ok()
            }
            "get_inheritable" | "set_inheritable" => {
                // SAFETY: F_GETFD needs no third argument. F_SETFD takes an int.
                let flags = unsafe { libc::fcntl(raw, libc::F_GETFD) };
                if flags < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                if n == "get_inheritable" {
                    return Ok(V::bool(flags & libc::FD_CLOEXEC == 0));
                }
                let flags = if arg != 0 {
                    flags & !libc::FD_CLOEXEC
                } else {
                    flags | libc::FD_CLOEXEC
                };
                if unsafe { libc::fcntl(raw, libc::F_SETFD, flags) } < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                ok()
            }
            _ => Err(unsupported(format!("os.{n}"))),
        }
    }
}

impl Vm {
    pub fn close_range(&mut self, lo: i32, hi: i32) -> Py {
        // A range can span billions of unused numbers. Only descriptors
        // owned by the guest may be closed, never the runtime's internal FDs.
        let keys: Vec<_> = self
            .descriptors
            .keys()
            .copied()
            .filter(|fd| (lo..hi).contains(fd))
            .collect();
        for fd in keys {
            if let Some(handle) = self.descriptors.remove(&fd) {
                handle.borrow_mut().take();
            }
        }
        ok()
    }

    pub fn duplicate_to(&mut self, from: i32, to: i32, inheritable: bool) -> Py {
        use std::os::fd::IntoRawFd;
        if to < 0 {
            return Err(bad_fd());
        }
        let src = self.raw_descriptor(from)?;
        if from == to {
            if !inheritable {
                return Err(os_error(io::Error::from_raw_os_error(libc::EINVAL)));
            }
            return Ok(V::int(to.into()));
        }
        let prior = self.descriptors.get(&to).cloned();
        let mapped = prior
            .as_ref()
            .and_then(|h| h.borrow().as_ref().map(AsRawFd::as_raw_fd));
        // Ignore hidden descriptors, even if the caller guesses their number.
        // Standard streams are mirrored by owned duplicates, never by File(1).
        if to > 2 && mapped != Some(to) && unsafe { libc::fcntl(to, libc::F_GETFD) } >= 0 {
            return Err(bad_fd());
        }
        if mapped == Some(to) {
            let file = prior.as_ref().unwrap().borrow_mut().take().unwrap();
            let _ = file.into_raw_fd();
        }
        let flags = if inheritable { 0 } else { libc::O_CLOEXEC };
        // SAFETY: on success dup3 atomically replaces the unowned destination.
        // A failure leaves it open, so transfer it back to the original handle.
        if unsafe { libc::dup3(src, to, flags) } < 0 {
            let e = io::Error::last_os_error();
            if mapped == Some(to) {
                prior
                    .as_ref()
                    .unwrap()
                    .borrow_mut()
                    .replace(unsafe { File::from_raw_fd(to) });
            }
            return Err(os_error(e));
        }
        if to <= 2 {
            self.descriptors.remove(&to);
            if let Some(prior) = prior {
                prior.borrow_mut().take();
            }
        } else {
            let file = unsafe { File::from_raw_fd(to) };
            if let Some(prior) = prior.filter(|_| mapped.is_some()) {
                prior.borrow_mut().replace(file);
            } else {
                self.remember_file(file);
            }
        }
        Ok(V::int(to.into()))
    }
}
