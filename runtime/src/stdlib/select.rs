use super::*;
use std::os::fd::AsRawFd;
use std::time::Instant;

impl Vm {
    pub(super) fn poll_fds(&mut self, args: &[V], kw: &Kw) -> Py {
        no_kw("poll", kw)?;
        arity("poll", args, 2, 2)?;
        let mut entries = vec![];
        let mut invalid = false;
        for item in self.collect_iter(&args[0])? {
            let pair = self.collect_iter(&item)?;
            if pair.len() != 2 {
                return Err(value_error("expected (fd, events)"));
            }
            let fd = self.fd_from(&pair[0])?;
            let events = u16::try_from(self.index(&pair[1])?)
                .map_err(|_| overflow("event mask out of range"))?;
            if fd < 0 {
                return Err(value_error("file descriptor cannot be a negative integer"));
            }
            entries.push((fd, events as i16));
        }
        let delay = self.process_int(&args[1])?;
        let mut polls = vec![];
        for &(fd, events) in &entries {
            let raw = match self.file_handle(fd) {
                Ok(h) => h.borrow().as_ref().unwrap().as_raw_fd(),
                Err(_) => {
                    invalid = true;
                    -1
                }
            };
            polls.push(libc::pollfd {
                fd: raw,
                events,
                revents: 0,
            });
        }
        let start = Instant::now();
        loop {
            let ms = if invalid {
                0
            } else if delay < 0 {
                -1
            } else {
                (delay as i64 - start.elapsed().as_millis() as i64).max(0) as i32
            };
            let timeout = (ms >= 0).then(|| std::time::Duration::from_millis(ms as u64));
            match signals::poll(&mut polls, timeout) {
                Ok(_) => break,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                    self.check_signals()?
                }
                Err(error) => return Err(os_error(error)),
            }
        }
        let mut result = vec![];
        for ((fd, _), item) in entries.into_iter().zip(polls) {
            let mask = if item.fd < 0 {
                libc::POLLNVAL
            } else {
                item.revents
            };
            if mask != 0 {
                result.push(V::tuple(vec![
                    V::int(fd.into()),
                    V::int(i64::from(mask as u16)),
                ]));
            }
        }
        Ok(V::list(result))
    }
}

impl Vm {
    pub(super) fn epoll_op(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        use std::{fs::File, os::fd::FromRawFd};
        no_kw(n, kw)?;
        match n {
            "_select.epoll_create" => {
                arity(n, args, 1, 1)?;
                let flags = self.process_int(&args[0])?;
                // SAFETY: on success this function takes sole ownership.
                let fd = unsafe { libc::epoll_create1(flags | libc::EPOLL_CLOEXEC) };
                if fd < 0 {
                    return Err(os_error(std::io::Error::last_os_error()));
                }
                let file = unsafe { File::from_raw_fd(fd) };
                Ok(V::int(self.remember_file(file).into()))
            }
            "_select.epoll_ctl" => {
                arity(n, args, 4, 4)?;
                let ep = self.fd_from(&args[0])?;
                let op = self.process_int(&args[1])?;
                let fd = self.fd_from(&args[2])?;
                let mask = self.index(&args[3])? as u32;
                let target = self.raw_descriptor(fd)?;
                let source = self.raw_descriptor(ep)?;
                // Preserve the public fd for standard streams backed by a
                // private duplicate. The kernel copies the full event.
                let mut event = libc::epoll_event {
                    events: mask,
                    u64: fd as u64,
                };
                if unsafe { libc::epoll_ctl(source, op, target, &mut event) } < 0 {
                    return Err(os_error(std::io::Error::last_os_error()));
                }
                ok()
            }
            _ => {
                arity(n, args, 3, 3)?;
                let ep = self.fd_from(&args[0])?;
                let delay = self.process_int(&args[1])?;
                let max = self.process_int(&args[2])?;
                if max <= 0 {
                    return Err(value_error(format!(
                        "maxevents must be greater than 0, got {max}"
                    )));
                }
                let mut events = Vec::<libc::epoll_event>::new();
                events
                    .py_reserve_exact(max as usize)
                    .map_err(|_| err("MemoryError", "cannot allocate epoll events"))?;
                let start = Instant::now();
                loop {
                    let fd = self.raw_descriptor(ep)?;
                    let ms = if delay < 0 {
                        -1
                    } else {
                        (i64::from(delay) - start.elapsed().as_millis() as i64).max(0) as i32
                    };
                    let status = signals::wait_masked(ms != 0, |mask| {
                        // SAFETY: the buffer has capacity for max events. The
                        // original signal mask remains live for the call.
                        unsafe { libc::epoll_pwait(fd, events.as_mut_ptr(), max, ms, mask) }
                    });
                    match status {
                        Ok(count) => {
                            // SAFETY: the kernel initialized exactly count entries.
                            unsafe { events.set_len(count) }
                            return Ok(V::list(
                                events
                                    .into_iter()
                                    .map(|ev| {
                                        V::tuple(vec![
                                            V::int(ev.u64 as i64),
                                            V::int(i64::from(ev.events)),
                                        ])
                                    })
                                    .collect(),
                            ));
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                            self.check_signals()?
                        }
                        Err(error) => return Err(os_error(error)),
                    }
                }
            }
        }
    }
}
