//! Scatter/gather I/O. Each exporter stays alive throughout the syscall.
//! Staging buffers allow aliased and overlapping Python memoryviews without
//! ever handing the kernel multiple mutable Rust borrows of the same storage.
use super::*;
use std::io;

pub(super) const NAMES: &str = "readv writev preadv pwritev posix_fallocate posix_fadvise lockf";

pub(super) fn init(attrs: &V) {
    export(attrs, "os", NAMES);
    macro_rules! flags{($($name:ident),*)=>{$(attrs.put(stringify!($name),V::int(libc::$name.into()));)*}}
    flags!(
        RWF_APPEND,
        RWF_DSYNC,
        RWF_HIPRI,
        RWF_NOWAIT,
        RWF_SYNC,
        POSIX_FADV_NORMAL,
        POSIX_FADV_RANDOM,
        POSIX_FADV_SEQUENTIAL,
        POSIX_FADV_WILLNEED,
        POSIX_FADV_DONTNEED,
        POSIX_FADV_NOREUSE,
        F_LOCK,
        F_TLOCK,
        F_TEST,
        F_ULOCK
    );
    attrs.put("RWF_ATOMIC", V::int(0x40));
}

fn c_int(value: i64) -> Py<i32> {
    i32::try_from(value).map_err(|_| overflow("value out of range for C int"))
}

impl Vm {
    pub(super) fn vector_io(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        match n {
            "posix_fallocate" | "posix_fadvise" => {
                let count = if n == "posix_fallocate" { 3 } else { 4 };
                arity(n, args, count, count)?;
                let id = self.fd_from(&args[0])?;
                let offset = self.index(&args[1])?;
                let length = self.index(&args[2])?;
                let advice = args
                    .get(3)
                    .map(|v| self.index(v).and_then(c_int))
                    .transpose()?;
                let fd = self.raw_descriptor(id)?;
                // SAFETY: all parameters are scalar. These return error numbers
                // directly, rather than setting errno on failure.
                let rc = unsafe {
                    if let Some(a) = advice {
                        libc::posix_fadvise(fd, offset, length, a)
                    } else {
                        libc::posix_fallocate(fd, offset, length)
                    }
                };
                if rc != 0 {
                    return Err(os_error(io::Error::from_raw_os_error(rc)));
                }
                return ok();
            }
            "lockf" => {
                arity(n, args, 3, 3)?;
                let id = self.fd_from(&args[0])?;
                let command = c_int(self.index(&args[1])?)?;
                let length = self.index(&args[2])?;
                self.audit(
                    "os.lockf",
                    &[V::int(id.into()), V::int(command.into()), V::int(length)],
                )?;
                let fd = self.raw_descriptor(id)?;
                // SAFETY: fd is owned by a live managed file.
                if unsafe { libc::lockf(fd, command, length) } < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                return ok();
            }
            "readv" | "writev" => arity(n, args, 2, 2)?,
            _ => arity(n, args, 3, 4)?,
        };
        let id = self.fd_from(&args[0])?;
        let offset = args.get(2).map(|v| self.index(v)).transpose()?;
        let flags = args
            .get(3)
            .map(|v| self.index(v).and_then(c_int))
            .transpose()?
            .unwrap_or(0);
        let read = matches!(n, "readv" | "preadv");
        let buffers = self.collect_sequence(&args[1]).map_err(|e| {
            if e.is_err("TypeError") {
                ty(format!("{n}() arg 2 must be a sequence"))
            } else {
                e
            }
        })?;
        // Linux UIO_MAXIOV, checked before allocating any backing vectors.
        if buffers.len() > 1024 {
            return Err(os_error(io::Error::from_raw_os_error(libc::EINVAL)));
        }
        let mut views = Vec::with_capacity(buffers.len());
        let mut storage = Vec::with_capacity(buffers.len());
        for b in &buffers {
            let view = self.acquire_buffer(b, i64::from(read))?;
            let Some(Obj::Memory(m)) = view.obj() else {
                unreachable!()
            };
            m.check_flags(i64::from(read))?;
            let mut bytes = Vec::new();
            bytes
                .try_reserve_exact(m.nbytes())
                .map_err(|_| err("MemoryError", ""))?;
            if read {
                bytes.resize(m.nbytes(), 0)
            } else {
                m.read_contiguous(|b| {
                    bytes.extend_from_slice(b);
                    Ok(())
                })?
            }
            storage.push(bytes);
            views.push(view);
        }
        let iov: Vec<_> = storage
            .iter_mut()
            .map(|b| libc::iovec {
                iov_base: b.as_mut_ptr().cast(),
                iov_len: b.len(),
            })
            .collect();
        let fd = self.raw_descriptor(id)?;
        let count = iov.len() as i32;
        let ptr = iov.as_ptr();
        // SAFETY: each iovec references distinct live storage of the specified
        // size. The descriptor and vectors cannot change during the call.
        let rc = unsafe {
            match (read, offset) {
                (true, None) => libc::readv(fd, ptr, count),
                (false, None) => libc::writev(fd, ptr, count),
                (true, Some(pos)) => libc::preadv2(fd, ptr, count, pos, flags),
                (false, Some(pos)) => libc::pwritev2(fd, ptr, count, pos, flags),
            }
        };
        if rc < 0 {
            return Err(os_error(io::Error::last_os_error()));
        }
        if read {
            let mut remaining = rc as usize;
            for (view, data) in views.iter().zip(storage) {
                if remaining == 0 {
                    break;
                }
                let Some(Obj::Memory(m)) = view.obj() else {
                    unreachable!()
                };
                let used = remaining.min(data.len());
                m.write_contiguous(0, &data[..used])?;
                remaining -= used;
            }
        }
        Ok(V::int(rc as i64))
    }
}
