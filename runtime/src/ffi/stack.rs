//! Keep the VM on the process's initial thread. Running it in a pthread while
//! the initial thread waits in join would preclude resuming a forked child.
//! Both supported Linux ABIs grow downwards and accept page-aligned stacks.
use std::{io, panic::AssertUnwindSafe, ptr};

const STACK_SIZE: usize = 128 * 1024 * 1024;
const RESERVE: usize = 2 * 1024 * 1024;

pub(super) fn run(body: impl FnOnce(usize) -> i32) -> io::Result<i32> {
    // SAFETY: an anonymous mapping has no backing descriptor. Leave one
    // guard page inaccessible below the usable part of the mapping.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if page <= 0 {
        return Err(io::Error::last_os_error());
    }
    let len = STACK_SIZE + page as usize;
    let mapping = unsafe {
        libc::mmap(
            ptr::null_mut(),
            len,
            libc::PROT_NONE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_STACK,
            -1,
            0,
        )
    };
    if mapping == libc::MAP_FAILED {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the address after the guard is aligned and STACK_SIZE bytes
    // lie entirely within the anonymous allocation we still own.
    let base = unsafe { mapping.cast::<u8>().add(page as usize) };
    let result =
        if unsafe { libc::mprotect(base.cast(), STACK_SIZE, libc::PROT_READ | libc::PROT_WRITE) }
            == 0
        {
            let floor = base.addr() + RESERVE;
            // SAFETY: psm returns to this stack. The closure cannot unwind across
            // the switch, only an integer is returned, and the VM is dropped on
            // its own stack before the mapping below is released.
            let status = unsafe {
                psm::on_stack(base, STACK_SIZE, move || {
                    std::panic::catch_unwind(AssertUnwindSafe(|| body(floor))).unwrap_or(70)
                })
            };
            Ok(status)
        } else {
            Err(io::Error::last_os_error())
        };
    // SAFETY: execution and all stack borrows have returned to the caller.
    unsafe {
        libc::munmap(mapping, len);
    }
    result
}
