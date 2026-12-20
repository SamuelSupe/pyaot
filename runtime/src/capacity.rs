//! Check Python-supplied lengths before passing them to an allocator. A size
//! can fit Py_ssize_t and still be outside any possible user address space.
//! In particular, some x86-64 translation layers abort on such a mapping
//! instead of returning ENOMEM. Smaller requests still go to try_reserve.
use super::*;

// Keep the constructor's overflow boundary separate from allocation failure.
// The 64-bit reference counts 32 header bytes and the trailing NUL. This
// applies to bytes(n) and int.to_bytes(n), but not sequence repetition.
pub(crate) fn bytes_length(count: usize) -> Py<()> {
    if count > isize::MAX as usize - 33 {
        return Err(overflow("byte string is too large"));
    }
    Ok(())
}

pub(crate) struct NoCapacity;
impl From<NoCapacity> for V {
    fn from(_: NoCapacity) -> Self {
        err("MemoryError", "")
    }
}

fn check<T>(len: usize, additional: usize) -> Result<(), NoCapacity> {
    // Even five-level x86-64 paging has at most 56 user address bits.
    // Both supported Linux targets reserve part of that span for the image.
    if len
        .saturating_add(additional)
        .saturating_mul(size_of::<T>())
        >= (1usize << 56)
    {
        return Err(NoCapacity);
    }
    Ok(())
}

pub(crate) trait PyReserve {
    fn py_reserve_exact(&mut self, additional: usize) -> Result<(), NoCapacity>;
    fn py_reserve(&mut self, additional: usize) -> Result<(), NoCapacity>;
}

impl<T> PyReserve for Vec<T> {
    fn py_reserve_exact(&mut self, additional: usize) -> Result<(), NoCapacity> {
        check::<T>(self.len(), additional)?;
        self.try_reserve_exact(additional).map_err(|_| NoCapacity)
    }
    fn py_reserve(&mut self, additional: usize) -> Result<(), NoCapacity> {
        check::<T>(self.len(), additional)?;
        self.try_reserve(additional).map_err(|_| NoCapacity)
    }
}

impl PyReserve for String {
    fn py_reserve_exact(&mut self, additional: usize) -> Result<(), NoCapacity> {
        check::<u8>(self.len(), additional)?;
        self.try_reserve_exact(additional).map_err(|_| NoCapacity)
    }
    fn py_reserve(&mut self, additional: usize) -> Result<(), NoCapacity> {
        check::<u8>(self.len(), additional)?;
        self.try_reserve(additional).map_err(|_| NoCapacity)
    }
}
