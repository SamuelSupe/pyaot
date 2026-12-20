//! Linux POSIX shared-memory descriptors use the same ownership table as
//! open(), ftruncate() and mmap(). No raw descriptor outlives its V owner.
use super::*;
use std::{ffi::CString, fs::File, io, os::fd::FromRawFd};

pub(super) fn call(vm: &mut Vm, method: &str, args: &[V], kw: &Kw) -> Py {
    let (name, flags, mode) = if method == "shm_open" {
        let [name, flags, mode] = named(method, args, kw, ["path", "flags", "mode"], 2)?;
        let flags =
            i32::try_from(vm.index(flags.unwrap())?).map_err(|_| overflow("flags out of range"))?;
        let mode = mode
            .map(|value| vm.index(value))
            .transpose()?
            .unwrap_or(0o777) as libc::mode_t;
        (name.unwrap(), Some(flags), mode)
    } else {
        let [name] = named(method, args, kw, ["path"], 1)?;
        (name.unwrap(), None, 0)
    };
    let path = CString::new(name.as_str()?).map_err(|_| value_error("embedded null character"))?;
    let failed = || descriptors::filename_error(io::Error::last_os_error(), name);
    if let Some(flags) = flags {
        // SAFETY: path is valid for this call. A successful shm_open returns
        // a new close-on-exec descriptor owned by the current process.
        let fd = unsafe { libc::shm_open(path.as_ptr(), flags, mode) };
        if fd < 0 {
            return Err(failed());
        }
        let file = unsafe { File::from_raw_fd(fd) };
        Ok(V::int(vm.remember_file(file).into()))
    } else {
        // SAFETY: the mapping and its descriptor are independent of the name.
        if unsafe { libc::shm_unlink(path.as_ptr()) } < 0 {
            return Err(failed());
        }
        ok()
    }
}
