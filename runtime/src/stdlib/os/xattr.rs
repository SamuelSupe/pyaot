//! Linux extended attributes. Names follow the filesystem encoding and
//! values remain binary, including embedded NULs and empty values.
use super::*;
use descriptors::{c_path, filename_error};
use std::{ffi::CString, io};

pub(super) const NAMES: &str = "listxattr getxattr setxattr removexattr";
const MAX: usize = 65536;

pub(super) fn init(attrs: &V) {
    export(attrs, "os", NAMES);
    attrs.put("XATTR_CREATE", V::int(libc::XATTR_CREATE.into()));
    attrs.put("XATTR_REPLACE", V::int(libc::XATTR_REPLACE.into()));
    attrs.put("XATTR_SIZE_MAX", V::int(MAX as i64));
}

enum Target {
    Fd(i32),
    Path(CString, bool),
}

impl Target {
    fn read(&self, key: Option<&CString>) -> io::Result<Vec<u8>> {
        for cap in [256, MAX] {
            let mut bytes = vec![0; cap];
            let ptr = bytes.as_mut_ptr();
            // SAFETY: the paths and keys are NUL terminated. Each call writes
            // into a live buffer of exactly cap bytes. No guest callbacks run.
            let used = unsafe {
                match (self, key) {
                    (Self::Fd(fd), Some(k)) => libc::fgetxattr(*fd, k.as_ptr(), ptr.cast(), cap),
                    (Self::Path(p, true), Some(k)) => {
                        libc::getxattr(p.as_ptr(), k.as_ptr(), ptr.cast(), cap)
                    }
                    (Self::Path(p, false), Some(k)) => {
                        libc::lgetxattr(p.as_ptr(), k.as_ptr(), ptr.cast(), cap)
                    }
                    (Self::Fd(fd), None) => libc::flistxattr(*fd, ptr.cast(), cap),
                    (Self::Path(p, true), None) => libc::listxattr(p.as_ptr(), ptr.cast(), cap),
                    (Self::Path(p, false), None) => libc::llistxattr(p.as_ptr(), ptr.cast(), cap),
                }
            };
            if used >= 0 {
                bytes.truncate(used as usize);
                return Ok(bytes);
            }
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(libc::ERANGE) || cap == MAX {
                return Err(e);
            }
        }
        unreachable!()
    }

    fn update(&self, key: &CString, data: Option<&[u8]>, flags: i32) -> io::Result<()> {
        let key = key.as_ptr();
        // SAFETY: data and both C strings are owned by the caller until
        // the syscall returns. The descriptor is resolved after auditing.
        let rc = unsafe {
            match (self, data) {
                (Self::Fd(fd), Some(b)) => {
                    libc::fsetxattr(*fd, key, b.as_ptr().cast(), b.len(), flags)
                }
                (Self::Path(p, true), Some(b)) => {
                    libc::setxattr(p.as_ptr(), key, b.as_ptr().cast(), b.len(), flags)
                }
                (Self::Path(p, false), Some(b)) => {
                    libc::lsetxattr(p.as_ptr(), key, b.as_ptr().cast(), b.len(), flags)
                }
                (Self::Fd(fd), None) => libc::fremovexattr(*fd, key),
                (Self::Path(p, true), None) => libc::removexattr(p.as_ptr(), key),
                (Self::Path(p, false), None) => libc::lremovexattr(p.as_ptr(), key),
            }
        };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Vm {
    pub(super) fn xattr(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        let (path, attr, value, flags, follow) = match n {
            "listxattr" => {
                arity(n, args, 0, 1)?;
                let [p, f] = named(n, args, kw, ["path", "follow_symlinks"], 0)?;
                (p, None, None, None, f)
            }
            "setxattr" => {
                arity(n, args, 0, 4)?;
                let [p, k, v, b, f] = named(
                    n,
                    args,
                    kw,
                    ["path", "attribute", "value", "flags", "follow_symlinks"],
                    3,
                )?;
                (p, k, v, b, f)
            }
            _ => {
                arity(n, args, 0, 2)?;
                let [p, k, f] = named(n, args, kw, ["path", "attribute", "follow_symlinks"], 2)?;
                (p, k, None, None, f)
            }
        };
        let input = match path {
            Some(v) if !v.is_none() && !v.storage().is_int() => self.filesystem_path(v)?,
            Some(v) => v.clone(),
            None => V::NONE,
        };
        let mut audit = vec![input.clone()];
        let number = if input.storage().is_int() {
            Some(self.fd_from(&input)?)
        } else {
            None
        };
        let path = if number.is_some() {
            None
        } else if n == "listxattr" && input.is_none() {
            Some(PathBuf::from("."))
        } else {
            Some(self.path(&input)?)
        };
        let file = path.as_deref().map(c_path).transpose()?;
        let key = if let Some(v) = attr {
            audit.push(v.clone());
            Some(c_path(&self.path(v)?)?)
        } else {
            None
        };
        let data = value
            .map(|v| self.with_buffer(v, false, |_, m| m.read_contiguous(|b| Ok(b.to_vec()))))
            .transpose()?;
        let flags = i32::try_from(flags.map(|v| self.index(v)).transpose()?.unwrap_or(0))
            .map_err(|_| overflow("flags out of range"))?;
        let follow = follow.map(|v| self.truth(v)).transpose()?.unwrap_or(true);
        if number.is_some() && !follow {
            return Err(value_error(format!(
                "{n}: cannot use fd and follow_symlinks together"
            )));
        }
        if let Some(bytes) = &data {
            audit.push(V::bytes(bytes.clone()));
            audit.push(V::int(flags.into()))
        }
        self.audit(&format!("os.{n}"), &audit)?;
        let target = if let Some(fd) = number {
            Target::Fd(self.raw_descriptor(fd)?)
        } else {
            Target::Path(file.unwrap(), follow)
        };
        let error = |e| {
            if path.is_some() {
                filename_error(e, &input)
            } else {
                os_error(e)
            }
        };
        match n {
            "listxattr" => {
                let bytes = target.read(None).map_err(error)?;
                Ok(V::list(
                    bytes
                        .split(|&b| b == 0)
                        .filter(|s| !s.is_empty())
                        .map(|s| V::str(codec::os_decode(s)))
                        .collect(),
                ))
            }
            "getxattr" => Ok(V::bytes(target.read(key.as_ref()).map_err(error)?)),
            _ => {
                target
                    .update(&key.unwrap(), data.as_deref(), flags)
                    .map_err(error)?;
                ok()
            }
        }
    }
}
