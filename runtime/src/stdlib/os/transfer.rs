//! Native descriptor-to-descriptor transfers. An explicit offset lives in a
//! local counter and does not advance that descriptor's file position.
use super::*;
use descriptors::c_path;
use std::{fs::File, io, os::fd::FromRawFd, ptr};

pub(super) const NAMES: &str =
    "copy_file_range sendfile splice pipe2 memfd_create fchdir truncate closerange dup2";

pub(super) fn init(attrs: &V) {
    export(attrs, "os", NAMES);
    macro_rules! flags{($($name:ident),*)=>{$(attrs.put(stringify!($name),V::int(libc::$name.into()));)*}}
    flags!(
        MFD_CLOEXEC,
        MFD_ALLOW_SEALING,
        MFD_HUGETLB,
        SPLICE_F_MOVE,
        SPLICE_F_NONBLOCK,
        SPLICE_F_MORE
    );
    // Linux hugetlb_encode.h encodes the base-two page exponent in bits 26..31.
    attrs.put("MFD_HUGE_SHIFT", V::int(26));
    attrs.put("MFD_HUGE_MASK", V::int(63));
    for (size, power) in [
        ("64KB", 16),
        ("512KB", 19),
        ("1MB", 20),
        ("2MB", 21),
        ("8MB", 23),
        ("16MB", 24),
        ("32MB", 25),
        ("256MB", 28),
        ("512MB", 29),
        ("1GB", 30),
        ("2GB", 31),
        ("16GB", 34),
    ] {
        attrs.put(&format!("MFD_HUGE_{size}"), V::int(power << 26));
    }
}

fn offset(value: &mut Option<i64>) -> *mut i64 {
    value.as_mut().map_or(ptr::null_mut(), ptr::from_mut)
}

impl Vm {
    pub(super) fn transfer(&mut self, name: &str, args: &[V], kw: &Kw) -> Py {
        match name {
            "closerange" => {
                no_kw(name, kw)?;
                arity(name, args, 2, 2)?;
                let low = self.fd_from(&args[0])?;
                let high = self.fd_from(&args[1])?;
                return self.close_range(low, high);
            }
            "dup2" => {
                let [src, dst, inherit] = named(name, args, kw, ["fd", "fd2", "inheritable"], 2)?;
                let from = self.fd_from(src.unwrap())?;
                let to = self.fd_from(dst.unwrap())?;
                let inherit = inherit.map(|v| self.truth(v)).transpose()?.unwrap_or(true);
                return self.duplicate_to(from, to, inherit);
            }
            "truncate" => {
                let [input, size] = named(name, args, kw, ["path", "length"], 2)?;
                let input = input.unwrap();
                if input.storage().is_int() {
                    return self.fd_extra("ftruncate", &[input.clone(), size.unwrap().clone()]);
                }
                let (filename, path) = self.path_argument(input)?;
                let p = c_path(&path)?;
                let size = self.index(size.unwrap())?;
                self.audit("os.truncate", &[filename.clone(), V::int(size)])?;
                // SAFETY: p remains a live, terminated C string.
                if unsafe { libc::truncate(p.as_ptr(), size) } < 0 {
                    return Err(descriptors::filename_error(
                        io::Error::last_os_error(),
                        &filename,
                    ));
                }
                return ok();
            }
            "fchdir" => {
                let [fd] = named(name, args, kw, ["fd"], 1)?;
                let id = self.fd_from(fd.unwrap())?;
                let fd = self.raw_descriptor(id)?;
                // SAFETY: fd is a valid descriptor held by the VM.
                if unsafe { libc::fchdir(fd) } < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                return ok();
            }
            "pipe2" => {
                no_kw(name, kw)?;
                arity(name, args, 1, 1)?;
                let flags = i32::try_from(self.index(&args[0])?)
                    .map_err(|_| overflow("invalid pipe flags"))?;
                let mut fds = [-1; 2];
                // SAFETY: pipe2 fills both entries with fresh descriptors.
                if unsafe { libc::pipe2(fds.as_mut_ptr(), flags) } < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                return Ok(V::tuple(
                    fds.map(|fd| {
                        V::int(self.remember_file(unsafe { File::from_raw_fd(fd) }).into())
                    })
                    .to_vec(),
                ));
            }
            "memfd_create" => {
                let [filename, flags] = named(name, args, kw, ["name", "flags"], 1)?;
                let file = c_path(&self.path(filename.unwrap())?)?;
                let flags = flags
                    .map(|v| self.index(v))
                    .transpose()?
                    .unwrap_or(libc::MFD_CLOEXEC.into());
                // SAFETY: name is terminated, ownership passes to File on success.
                let fd = unsafe { libc::memfd_create(file.as_ptr(), flags as u32) };
                if fd < 0 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                return Ok(V::int(
                    self.remember_file(unsafe { File::from_raw_fd(fd) }).into(),
                ));
            }
            _ => {}
        }
        let (src, dst, count, start, end, flags) = match name {
            "sendfile" => {
                let [dst, src, start, count] =
                    named(name, args, kw, ["out_fd", "in_fd", "offset", "count"], 4)?;
                (src, dst, count, start, None, None)
            }
            "copy_file_range" => {
                let [src, dst, count, start, end] = named(
                    name,
                    args,
                    kw,
                    ["src", "dst", "count", "offset_src", "offset_dst"],
                    3,
                )?;
                (src, dst, count, start, end, None)
            }
            _ => {
                let [src, dst, count, start, end, flags] = named(
                    name,
                    args,
                    kw,
                    ["src", "dst", "count", "offset_src", "offset_dst", "flags"],
                    3,
                )?;
                (src, dst, count, start, end, flags)
            }
        };
        let src = self.fd_from(src.unwrap())?;
        let dst = self.fd_from(dst.unwrap())?;
        let count = usize::try_from(self.index(count.unwrap())?)
            .map_err(|_| value_error("negative value for 'count' not allowed"))?;
        let mut start = start
            .filter(|v| !v.is_none())
            .map(|v| self.index(v))
            .transpose()?;
        let mut end = end
            .filter(|v| !v.is_none())
            .map(|v| self.index(v))
            .transpose()?;
        let flags = flags.map(|v| self.index(v)).transpose()?.unwrap_or(0);
        let src = self.raw_descriptor(src)?;
        let dst = self.raw_descriptor(dst)?;
        // SAFETY: all offset pointers are either null or unique locals of
        // Linux off_t width. No user code runs after resolving the descriptors.
        let result = unsafe {
            match name {
                "sendfile" => libc::sendfile(dst, src, offset(&mut start), count),
                "copy_file_range" => {
                    libc::copy_file_range(src, offset(&mut start), dst, offset(&mut end), count, 0)
                }
                _ => libc::splice(
                    src,
                    offset(&mut start),
                    dst,
                    offset(&mut end),
                    count,
                    flags as u32,
                ),
            }
        };
        if result < 0 {
            return Err(os_error(io::Error::last_os_error()));
        }
        Ok(V::int(result as i64))
    }
}
