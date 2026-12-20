//! Linux memory mappings. No pointer is exposed to managed code. Exports pin
//! the mapping, not a snapshot. Each read copies just the requested range
//! without constructing a Rust reference into externally mutable file pages.
use super::*;
use std::ffi::CString;
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd};
use std::ptr::{self, NonNull};

pub(super) fn init(ns: &V) {
    export(
        ns,
        "_mmap",
        "create length size close closed read write move resize flush advise set_name",
    );
    // SAFETY: sysconf with a constant selector takes no pointers.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    ns.put("PAGESIZE", V::int(page));
    ns.put("ALLOCATIONGRANULARITY", V::int(page));
    macro_rules! constants {($($c:ident),+)=>{$(
        ns.put(stringify!($c),V::int(libc::$c.into()));
    )+}}
    constants!(
        MAP_SHARED,
        MAP_PRIVATE,
        MAP_ANONYMOUS,
        MAP_ANON,
        MAP_NORESERVE,
        MAP_POPULATE,
        PROT_READ,
        PROT_WRITE,
        PROT_EXEC,
        MS_SYNC,
        MS_ASYNC,
        MS_INVALIDATE,
        MADV_NORMAL,
        MADV_RANDOM,
        MADV_SEQUENTIAL,
        MADV_WILLNEED,
        MADV_DONTNEED,
        MADV_DONTFORK,
        MADV_DOFORK,
        MADV_DONTDUMP,
        MADV_DODUMP,
        MADV_HUGEPAGE,
        MADV_NOHUGEPAGE,
        MADV_MERGEABLE,
        MADV_UNMERGEABLE,
        MADV_FREE,
        MADV_REMOVE,
        MAP_DENYWRITE,
        MAP_EXECUTABLE,
        MAP_STACK
    );
}

pub struct Mapped {
    state: RefCell<Option<Region>>,
    pub exports: Cell<usize>,
    pub readonly: bool,
}

struct Region {
    address: NonNull<libc::c_void>,
    len: usize,
    offset: u64,
    tracked: bool,
    file: Option<File>,
    anonymous: bool,
    shared: bool,
    readable: bool,
    access: i64,
}

impl Drop for Region {
    fn drop(&mut self) {
        // SAFETY: this is the unique owner of the current mapped area.
        unsafe {
            libc::munmap(self.address.as_ptr(), self.len);
        }
    }
}

fn invalid() -> V {
    value_error("mmap closed or invalid")
}
fn os_failure() -> V {
    os_error(io::Error::last_os_error())
}
fn too_large() -> V {
    overflow("memory mapped size is too large")
}
fn bounds() -> V {
    index_error("mmap index out of range")
}
fn readonly() -> V {
    ty("mmap can't modify a readonly memory map.")
}

impl Region {
    fn span(&self, at: usize, count: usize, step: i64) -> Py<()> {
        if count == 0 {
            return Ok(());
        }
        let last = (at as i128) + (count as i128 - 1) * step as i128;
        if step == 0 || at >= self.len || last < 0 || last >= self.len as i128 {
            return Err(bounds());
        }
        if let Some(file) = &self.file {
            let end = at.max(last as usize) as u64 + 1;
            if self.offset + end > file.metadata().map_err(os_error)?.len() {
                return Err(value_error("mmap backing file has been truncated"));
            }
        }
        Ok(())
    }
    fn check_track(&self) -> Py<()> {
        if !self.tracked {
            return Err(value_error(
                "mmap can't report size or resize with trackfd=False",
            ));
        }
        Ok(())
    }
    fn resize(&mut self, new_len: usize) -> Py<()> {
        self.check_track()?;
        if matches!(self.access, 1 | 3) {
            return Err(ty(
                "mmap can't resize a readonly or copy-on-write memory map.",
            ));
        }
        if new_len == 0 {
            return Err(os_error(io::Error::from_raw_os_error(libc::EINVAL)));
        }
        if self.shared && self.anonymous && new_len > self.len {
            return Err(value_error(
                "mmap can't resize a shared anonymous map to a larger size",
            ));
        }
        let end = self
            .offset
            .checked_add(new_len as u64)
            .filter(|v| *v <= i64::MAX as u64)
            .ok_or_else(too_large)?;
        let mut original = None;
        if let Some(file) = &self.file {
            let size = file.metadata().map_err(os_error)?.len();
            if end > size {
                file.set_len(end).map_err(os_error)?;
                original = Some((file, size))
            }
        }
        // SAFETY: no exported views exist and self uniquely owns this region.
        // On failure the old mapping is unchanged. Do not shrink a file
        // underneath that mapping before the kernel accepts the new size.
        let next = unsafe {
            libc::mremap(
                self.address.as_ptr(),
                self.len,
                new_len,
                libc::MREMAP_MAYMOVE,
            )
        };
        if next == libc::MAP_FAILED {
            let error = os_failure();
            if let Some((file, old_len)) = original {
                let _ = file.set_len(old_len);
            }
            return Err(error);
        }
        self.address = NonNull::new(next).expect("kernel returned address zero for mremap");
        self.len = new_len;
        if let Some(file) = &self.file
            && original.is_none()
        {
            file.set_len(end).map_err(os_error)?;
        }
        Ok(())
    }
}

impl Mapped {
    fn state(&self) -> Py<std::cell::Ref<'_, Region>> {
        std::cell::Ref::filter_map(self.state.borrow(), Option::as_ref).map_err(|_| invalid())
    }
    pub fn len(&self) -> Py<usize> {
        Ok(self.state()?.len)
    }
    pub fn writable(&self) -> Py<usize> {
        let len = self.len()?;
        if self.readonly {
            return Err(readonly());
        }
        Ok(len)
    }
    fn unpinned(&self) -> Py<()> {
        if self.exports.get() != 0 {
            return Err(err(
                "BufferError",
                "cannot close or resize an mmap with exported pointers",
            ));
        }
        Ok(())
    }
    pub fn read(&self, at: usize, count: usize, step: i64) -> Py<Vec<u8>> {
        let map = self.state()?;
        if !map.readable {
            return Err(ty("mmap is not readable"));
        }
        map.span(at, count, step)?;
        let mut bytes: Vec<u8> = Vec::new();
        bytes.py_reserve_exact(count)?;
        if count == 0 {
            return Ok(bytes);
        }
        // SAFETY: span validated both endpoints and the count, the mapping
        // is live under state() and there are no callbacks during the copy.
        // Use a raw address, never a reference spanning an external write.
        let data = map.address.as_ptr().cast::<u8>();
        unsafe {
            if step == 1 {
                libc::memcpy(bytes.as_mut_ptr().cast(), data.add(at).cast(), count);
                bytes.set_len(count);
            } else {
                for i in 0..count {
                    let offset = (at as i128 + i as i128 * step as i128) as usize;
                    bytes.push(ptr::read_volatile(data.add(offset)));
                }
            }
        }
        Ok(bytes)
    }
    pub fn write(&self, at: usize, data: &[u8], step: i64) -> Py<()> {
        self.writable()?;
        let map = self.state()?;
        map.span(at, data.len(), step)?;
        if data.is_empty() {
            return Ok(());
        }
        let target = map.address.as_ptr().cast::<u8>();
        // SAFETY: as above, with PROT_WRITE verified. Source bytes have
        // already been collected and cannot point into this mapping.
        unsafe {
            if step == 1 {
                libc::memcpy(target.add(at).cast(), data.as_ptr().cast(), data.len());
            } else {
                for (i, byte) in data.iter().enumerate() {
                    let offset = (at as i128 + i as i128 * step as i128) as usize;
                    ptr::write_volatile(target.add(offset), *byte);
                }
            }
        }
        Ok(())
    }
}

fn number(cx: &mut Vm, x: &V) -> Py<i32> {
    i32::try_from(cx.index(x)?).map_err(|_| overflow("integer out of range"))
}

fn create(cx: &mut Vm, args: &[V]) -> Py {
    let descriptor = number(cx, &args[0])?;
    let mut len = usize::try_from(cx.index(&args[1])?)
        .map_err(|_| overflow("mmap length must be positive"))?;
    let mut flags = number(cx, &args[2])?;
    let prot = number(cx, &args[3])?;
    let access = cx.index(&args[4])?;
    let offset = cx.index(&args[5])?;
    if offset < 0 {
        return Err(overflow("mmap offset must be positive"));
    }
    let tracked = cx.truth(&args[6])?;
    let anon = descriptor == -1;
    if anon {
        flags |= libc::MAP_ANONYMOUS
    }
    if flags
        & !(libc::MAP_SHARED
            | libc::MAP_PRIVATE
            | libc::MAP_ANONYMOUS
            | libc::MAP_NORESERVE
            | libc::MAP_POPULATE
            | libc::MAP_DENYWRITE
            | libc::MAP_EXECUTABLE
            | libc::MAP_STACK)
        != 0
        || !matches!(
            flags & (libc::MAP_SHARED | libc::MAP_PRIVATE),
            libc::MAP_SHARED | libc::MAP_PRIVATE
        )
        || (!anon && flags & libc::MAP_ANONYMOUS != 0)
        || prot & !(libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC) != 0
    {
        return Err(value_error("unsupported mmap flags"));
    }
    cx.audit(
        "mmap.__new__",
        &[
            V::int(descriptor.into()),
            V::int(len as i64),
            V::int(access),
            V::int(offset),
        ],
    )?;
    let mut file = None;
    let mut raw = -1;
    if !anon {
        raw = cx.raw_descriptor(descriptor)?;
        // SAFETY: the descriptor has been resolved and no code can close it
        // during duplication. The File takes ownership of this duplicate.
        let duplicate = unsafe { libc::fcntl(raw, libc::F_DUPFD_CLOEXEC, 3) };
        if duplicate < 0 {
            return Err(os_failure());
        }
        let owner = unsafe { File::from_raw_fd(duplicate) };
        let meta = owner.metadata().map_err(os_error)?;
        if !meta.is_file() {
            return Err(os_error(io::Error::from_raw_os_error(libc::ENODEV)));
        }
        if len == 0 {
            if meta.len() == 0 {
                return Err(value_error("cannot mmap an empty file"));
            }
            if offset as u64 >= meta.len() {
                return Err(value_error("mmap offset is greater than file size"));
            }
            len = usize::try_from(meta.len() - offset as u64).map_err(|_| too_large())?;
        } else if offset as u64 + len as u64 > meta.len() {
            return Err(value_error("mmap length is greater than file size"));
        }
        if tracked {
            raw = owner.as_raw_fd();
            file = Some(owner)
        }
    }
    if len > isize::MAX as usize || offset.checked_add(len as i64).is_none() {
        return Err(too_large());
    }
    // SAFETY: the kernel chooses the address, MAP_FIXED is never accepted.
    // Nothing can drop the resolved file between validation and this call.
    let address = unsafe { libc::mmap(ptr::null_mut(), len, prot, flags, raw, offset) };
    if address == libc::MAP_FAILED {
        return Err(os_failure());
    }
    let Some(address) = NonNull::new(address) else {
        unsafe {
            libc::munmap(address, len);
        }
        return Err(err("MemoryError", "null mapping address"));
    };
    let region = Region {
        address,
        len,
        offset: offset as u64,
        tracked,
        file,
        anonymous: anon,
        shared: flags & libc::MAP_SHARED != 0,
        readable: prot & libc::PROT_READ != 0,
        access,
    };
    Ok(V::new(Obj::Mapped(Box::new(Mapped {
        state: RefCell::new(Some(region)),
        exports: Cell::new(0),
        readonly: prot & libc::PROT_WRITE == 0,
    }))))
}

pub(super) fn call(cx: &mut Vm, name: &str, args: &[V], kw: &Kw) -> Py {
    no_kw(name, kw)?;
    let count = match name {
        "create" => 7,
        "length" | "close" | "closed" | "size" => 1,
        "resize" | "set_name" => 2,
        "read" | "write" | "flush" | "advise" | "move" => 4,
        _ => return Err(ty("unknown mapping operation")),
    };
    arity(name, args, count, count)?;
    if name == "create" {
        return create(cx, args);
    }
    let Some(Obj::Mapped(mapped)) = args[0].obj() else {
        return Err(ty("expected a mapping"));
    };
    let arg = |cx: &mut Vm, i: usize| usize::try_from(cx.index(&args[i])?).map_err(|_| bounds());
    match name {
        "closed" => Ok(V::bool(mapped.state.borrow().is_none())),
        "close" => {
            mapped.unpinned()?;
            mapped.state.take();
            ok()
        }
        "length" => Ok(V::int(mapped.len()? as i64)),
        "size" => {
            let map = mapped.state()?;
            map.check_track()?;
            if let Some(file) = &map.file {
                return Ok(V::big(file.metadata().map_err(os_error)?.len().into()));
            }
            Ok(V::int(map.len as i64))
        }
        "read" => {
            let start = arg(cx, 1)?;
            let count = arg(cx, 2)?;
            let step = cx.index(&args[3])?;
            Ok(V::bytes(mapped.read(start, count, step)?))
        }
        "write" => {
            let start = arg(cx, 1)?;
            let bytes = cx.buffer_bytes(&args[2])?;
            let step = cx.index(&args[3])?;
            mapped.write(start, &bytes, step)?;
            ok()
        }
        "move" => {
            let dest = arg(cx, 1)?;
            let src = arg(cx, 2)?;
            let count = arg(cx, 3)?;
            mapped.writable()?;
            let map = mapped.state()?;
            if !map.readable
                || src > map.len
                || dest > map.len
                || count > map.len - src
                || count > map.len - dest
            {
                return Err(value_error("source, destination, or count out of range"));
            }
            map.span(src, count, 1)?;
            map.span(dest, count, 1)?;
            let p = map.address.as_ptr().cast::<u8>();
            // SAFETY: both ranges are within the same live mapping and
            // memmove permits overlapping source and destination.
            unsafe {
                libc::memmove(p.add(dest).cast(), p.add(src).cast(), count);
            }
            ok()
        }
        "resize" => {
            let n = usize::try_from(cx.index(&args[1])?)
                .map_err(|_| value_error("new size out of range"))?;
            mapped.unpinned()?;
            mapped
                .state
                .borrow_mut()
                .as_mut()
                .ok_or_else(invalid)?
                .resize(n)?;
            ok()
        }
        "flush" | "advise" => {
            let start = arg(cx, 1)?;
            let n = arg(cx, 2)?;
            let option = number(cx, &args[3])?;
            let map = mapped.state()?;
            if start > map.len || n > map.len - start {
                return Err(value_error("range out of bounds"));
            }
            // SAFETY: constrain both syscalls to the caller's mapped area.
            // Advice that would poison pages or change protection is excluded.
            let ptr = unsafe { map.address.as_ptr().cast::<u8>().add(start).cast() };
            let status = if name == "flush" {
                unsafe { libc::msync(ptr, n, option) }
            } else {
                if !matches!(
                    option,
                    libc::MADV_NORMAL
                        | libc::MADV_RANDOM
                        | libc::MADV_SEQUENTIAL
                        | libc::MADV_WILLNEED
                        | libc::MADV_DONTNEED
                        | libc::MADV_DONTFORK
                        | libc::MADV_DOFORK
                        | libc::MADV_DONTDUMP
                        | libc::MADV_DODUMP
                        | libc::MADV_HUGEPAGE
                        | libc::MADV_NOHUGEPAGE
                        | libc::MADV_MERGEABLE
                        | libc::MADV_UNMERGEABLE
                        | libc::MADV_FREE
                        | libc::MADV_REMOVE
                ) {
                    return Err(os_error(io::Error::from_raw_os_error(libc::EINVAL)));
                }
                unsafe { libc::madvise(ptr, n, option) }
            };
            if status < 0 {
                return Err(os_failure());
            }
            ok()
        }
        "set_name" => {
            let map = mapped.state()?;
            if !map.anonymous {
                return Err(value_error("can only name anonymous memory mappings"));
            }
            let label = args[1].as_str()?;
            if label.len() > 66 {
                return Err(value_error("name too long"));
            }
            let name = CString::new(format!("pyaot:mmap:{label}"))
                .map_err(|_| value_error("embedded null byte"))?;
            // CPython validates the label in production, annotating VMAs only
            // in a developer build. Some kernels do not support naming them.
            if !cfg!(debug_assertions) {
                return ok();
            }
            // SAFETY: Linux copies the bounded NUL-terminated name synchronously.
            if unsafe {
                libc::prctl(
                    libc::PR_SET_VMA,
                    libc::PR_SET_VMA_ANON_NAME,
                    map.address.as_ptr(),
                    map.len,
                    name.as_ptr(),
                )
            } < 0
            {
                return Err(os_failure());
            }
            ok()
        }
        _ => unreachable!(),
    }
}
