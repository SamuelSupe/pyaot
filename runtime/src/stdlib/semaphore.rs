//! POSIX process semaphores. A fork-context semaphore is unlinked immediately
//! after creation. Each inherited mapping stays valid until its last close.
use super::*;
use std::{ffi::CString, io, ptr::NonNull, time::Duration};

pub(crate) struct Semaphore(NonNull<libc::sem_t>);

impl Drop for Semaphore {
    fn drop(&mut self) {
        // SAFETY: exactly one close per successful sem_open in this process.
        unsafe {
            libc::sem_close(self.0.as_ptr());
        }
    }
}

fn sem_name(value: &V) -> Py<CString> {
    CString::new(value.as_str()?).map_err(|_| value_error("embedded null character"))
}
fn last_error() -> V {
    os_error(io::Error::last_os_error())
}

impl Semaphore {
    fn open(name: &V, initial: Option<u32>, unlink: bool) -> Py {
        let path = sem_name(name)?;
        // SAFETY: the name is a live C string and O_CREAT receives mode
        // and value as the two additional unsigned-int arguments.
        let handle = unsafe {
            if let Some(value) = initial {
                libc::sem_open(path.as_ptr(), libc::O_CREAT | libc::O_EXCL, 0o600u32, value)
            } else {
                libc::sem_open(path.as_ptr(), 0)
            }
        };
        if handle == libc::SEM_FAILED {
            return Err(last_error());
        }
        let owned = Self(NonNull::new(handle).ok_or_else(last_error)?);
        // SAFETY: unlink only removes the name, not our open mapping.
        if unlink && unsafe { libc::sem_unlink(path.as_ptr()) } < 0 {
            return Err(last_error());
        }
        Ok(V::new(Obj::Semaphore(owned)))
    }
    fn value(&self) -> Py<i32> {
        let mut count = 0;
        // SAFETY: count is writable and the handle remains borrowed.
        if unsafe { libc::sem_getvalue(self.0.as_ptr(), &mut count) } < 0 {
            return Err(last_error());
        }
        Ok(count.max(0))
    }
    fn deadline(seconds: f64) -> Py<libc::timespec> {
        let invalid = || os_error(io::Error::from_raw_os_error(libc::EINVAL));
        let delay = Duration::try_from_secs_f64(seconds).map_err(|_| invalid())?;
        let mut now = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: CLOCK_REALTIME is sem_timedwait's specified clock.
        if unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut now) } < 0 {
            return Err(last_error());
        }
        let nanos = now.tv_nsec + i64::from(delay.subsec_nanos());
        let end = i128::from(now.tv_sec)
            + i128::from(delay.as_secs())
            + i128::from(nanos / 1_000_000_000);
        Ok(libc::timespec {
            tv_sec: i64::try_from(end).map_err(|_| invalid())?,
            tv_nsec: nanos % 1_000_000_000,
        })
    }

    fn acquire(&self, vm: &mut Vm, blocking: bool, timeout: &V) -> Py {
        // Conversion can call user code even in nonblocking mode. Only a
        // contended acquisition needs a representable absolute deadline.
        let seconds = if timeout.is_none() {
            None
        } else {
            Some(timeout_seconds(vm, timeout)?)
        };
        let mut immediate = true;
        let mut until = None;
        loop {
            if signals::pending() {
                vm.check_signals()?
            }
            // SAFETY: both the owned handle and the optional absolute
            // deadline remain valid for the entire blocking call.
            let rc = unsafe {
                if immediate {
                    libc::sem_trywait(self.0.as_ptr())
                } else if let Some(deadline) = &until {
                    libc::sem_timedwait(self.0.as_ptr(), deadline)
                } else {
                    libc::sem_wait(self.0.as_ptr())
                }
            };
            if rc == 0 {
                return Ok(V::TRUE);
            }
            let e = io::Error::last_os_error();
            match e.raw_os_error() {
                Some(libc::EINTR) => vm.check_signals()?,
                Some(libc::EAGAIN) if immediate && blocking => {
                    if let Some(delay) = seconds {
                        if delay == 0.0 {
                            return Ok(V::FALSE);
                        }
                        until = Some(Self::deadline(delay)?);
                    }
                    immediate = false;
                }
                Some(libc::EAGAIN | libc::ETIMEDOUT) => return Ok(V::FALSE),
                _ => return Err(os_error(e)),
            }
        }
    }
}

fn timeout_seconds(vm: &mut Vm, value: &V) -> Py<f64> {
    let seconds = if value.is_user() && !value.storage().is_float() {
        vm.real(value)?
    } else {
        value.as_f64()?
    };
    // On the Linux reference, negative delays and NaN still allow the
    // immediate attempt, but do not wait for a future release.
    Ok(seconds.max(0.0))
}

pub(super) fn call(vm: &mut Vm, name: &str, args: &[V], kw: &Kw) -> Py {
    no_kw(name, kw)?;
    let count = match name {
        "create" | "acquire" => 3,
        "release" => 2,
        _ => 1,
    };
    arity(name, args, count, count)?;
    match name {
        "timeout" => return timeout_seconds(vm, &args[0]).map(V::float),
        "create" => {
            let initial = u32::try_from(vm.index(&args[1])?)
                .map_err(|_| value_error("semaphore initial value out of range"))?;
            return Semaphore::open(&args[0], Some(initial), vm.truth(&args[2])?);
        }
        "reopen" => return Semaphore::open(&args[0], None, false),
        "unlink" => {
            let name = sem_name(&args[0])?;
            // SAFETY: the owned name is a valid null-terminated string.
            if unsafe { libc::sem_unlink(name.as_ptr()) } < 0 {
                return Err(last_error());
            }
            return ok();
        }
        _ => {}
    }
    let Some(Obj::Semaphore(sem)) = args[0].obj() else {
        return Err(ty("invalid semaphore handle"));
    };
    match name {
        "acquire" => {
            let block = vm.truth(&args[1])?;
            sem.acquire(vm, block, &args[2])
        }
        "release" => {
            if i64::from(sem.value()?) >= args[1].as_i64()? {
                return Err(value_error("semaphore or lock released too many times"));
            }
            // SAFETY: the argument holds an owning reference.
            if unsafe { libc::sem_post(sem.0.as_ptr()) } < 0 {
                return Err(last_error());
            }
            ok()
        }
        "value" => Ok(V::int(sem.value()?.into())),
        _ => Err(attr_error(&args[0], name)),
    }
}
