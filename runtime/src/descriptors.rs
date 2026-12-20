//! File descriptors explicitly created by the program. The OS descriptor
//! remains owned by a File for its entire lifetime.
use super::*;
mod files;
pub use files::{Handle, ManagedFile, c_path, filename_error, path_error};
use std::{
    fs::File,
    io::{Read, Write},
    os::fd::{AsRawFd, OwnedFd},
};

fn bad_fd() -> V {
    os_error(std::io::Error::from_raw_os_error(libc::EBADF))
}
fn number(value: &V) -> Py<i32> {
    value
        .as_i64()?
        .try_into()
        .map_err(|_| overflow("file descriptor out of range"))
}
impl Vm {
    fn register_fd(&mut self, file: File) -> V {
        V::int(i64::from(self.remember_file(file)))
    }
    pub(crate) fn descriptor_io<T>(
        &mut self,
        handle: &Handle,
        mut operation: impl FnMut(&mut File) -> std::io::Result<T>,
    ) -> Py<T> {
        loop {
            // A handler may close this handle or use the same descriptor
            // recursively. Release the borrow before running user code.
            let result = operation(handle.borrow_mut().as_mut().ok_or_else(bad_fd)?);
            match result {
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                    self.check_signals()?
                }
                other => return other.map_err(os_error),
            }
        }
    }

    pub fn descriptor_call(&mut self, n: &str, args: &[V]) -> Py {
        if n == "pipe" {
            arity(n, args, 0, 0)?;
            let (read, write) = std::io::pipe().map_err(os_error)?;
            let r = self.register_fd(File::from(OwnedFd::from(read)));
            let w = self.register_fd(File::from(OwnedFd::from(write)));
            return Ok(V::tuple(vec![r, w]));
        }
        let count = if matches!(n, "read" | "write" | "set_blocking") {
            2
        } else {
            1
        };
        arity(n, args, count, count)?;
        let fd = number(&args[0])?;
        let blocking = if n == "set_blocking" {
            self.truth(&args[1])?
        } else {
            false
        };
        let handle = self.file_handle(fd)?;
        if n == "read" {
            let count = args[1].as_i64()?;
            if count < 0 {
                return Err(os_error(std::io::Error::from_raw_os_error(libc::EINVAL)));
            }
            let mut bytes = vec![0; count.min(1 << 20) as usize];
            let used = self.descriptor_io(&handle, |file| file.read(&mut bytes))?;
            bytes.truncate(used);
            return Ok(V::bytes(bytes));
        }
        if n == "write" {
            let data = methods::binary::bytes_data(&args[1])?;
            let count = self.descriptor_io(&handle, |file| file.write(&data))?;
            return Ok(V::int(count as i64));
        }
        let mut guard = handle.borrow_mut();
        let file = guard.as_mut().ok_or_else(bad_fd)?;
        match n {
            "dup" => {
                let duplicate = file.try_clone().map_err(os_error)?;
                Ok(self.register_fd(duplicate))
            }
            "close" => {
                guard.take();
                ok()
            }
            "get_blocking" | "set_blocking" => {
                // SAFETY: fd names the borrowed file. F_GETFL takes no result
                // pointer and F_SETFL receives the documented integer flags.
                let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
                if flags < 0 {
                    return Err(os_error(std::io::Error::last_os_error()));
                }
                if n == "get_blocking" {
                    return Ok(V::bool(flags & libc::O_NONBLOCK == 0));
                }
                let new_flags = if blocking {
                    flags & !libc::O_NONBLOCK
                } else {
                    flags | libc::O_NONBLOCK
                };
                if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETFL, new_flags) } < 0 {
                    return Err(os_error(std::io::Error::last_os_error()));
                }
                ok()
            }
            _ => Err(unsupported(format!("os.{n}"))),
        }
    }
}
