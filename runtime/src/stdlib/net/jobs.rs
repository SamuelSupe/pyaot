//! Blocking I/O jobs never receive a Python value. The eventfd wakes the
//! same selector as a socket, with no Python polling or helper interpreter.
use super::*;
use address::{Answer, Query};
use std::os::unix::fs::FileExt;
use std::{
    io::Write,
    os::fd::FromRawFd,
    sync::{Arc, Mutex, Weak, mpsc},
};

enum Work {
    Lookup(Query),
    ReadAt(File, u64, usize),
}
enum Output {
    Lookup(Answer),
    Data(Vec<u8>),
}
impl Work {
    fn run(self) -> io::Result<Output> {
        match self {
            Self::Lookup(query) => query.run().map(Output::Lookup),
            Self::ReadAt(file, offset, len) => {
                let mut buf = vec![0; len];
                let n = file.read_at(&mut buf, offset)?;
                buf.truncate(n);
                Ok(Output::Data(buf))
            }
        }
    }
}

struct Job {
    _in_flight: Arc<()>,
    query: Work,
    signal: Weak<File>,
    send: mpsc::Sender<io::Result<Output>>,
}
struct Pending {
    fd: i32,
    handle: descriptors::Handle,
    _signal: Arc<File>,
    result: mpsc::Receiver<io::Result<Output>>,
}
struct Pool {
    workers: Vec<std::thread::JoinHandle<()>>,
    send: mpsc::Sender<Job>,
    in_flight: Arc<()>,
}
#[derive(Default)]
pub(crate) struct IoWorkers {
    pool: Option<Pool>,
    requests: HashMap<i64, Pending>,
    next: i64,
}

impl IoWorkers {
    pub(crate) fn prepare_fork(&mut self) -> io::Result<bool> {
        // Only the calling VM can consume an outstanding request. Waiting
        // for it here would prevent the event loop from making progress.
        if !self.requests.is_empty() {
            return Err(io::Error::from_raw_os_error(libc::EAGAIN));
        }
        let Some(pool) = &self.pool else {
            return Ok(true);
        };
        // A cancelled job may still be blocked in a resolver or pread().
        // A completed job can also be returning from its eventfd write.
        // Let the caller retry without joining a potentially blocked worker.
        if Arc::strong_count(&pool.in_flight) != 1 {
            return Ok(false);
        }
        let pool = self.pool.take().unwrap();
        drop(pool.send);
        for thread in pool.workers {
            let _ = thread.join();
        }
        Ok(true)
    }
}

fn workers() -> io::Result<Pool> {
    let (send, recv) = mpsc::channel::<Job>();
    let queue = Arc::new(Mutex::new(recv));
    let mut workers = Vec::with_capacity(4);
    for _ in 0..4 {
        let queue = queue.clone();
        let previous = signals::block_for_launcher();
        let started = std::thread::Builder::new()
            .name("pyaot-io".into())
            .spawn(move || {
                loop {
                    let job = match queue.lock().unwrap_or_else(|p| p.into_inner()).recv() {
                        Ok(job) => job,
                        Err(_) => break,
                    };
                    if job.signal.strong_count() == 0 {
                        continue;
                    }
                    let result = job.query.run();
                    if let Some(file) = job.signal.upgrade()
                        && job.send.send(result).is_ok()
                    {
                        let _ = file.as_ref().write_all(&1u64.to_ne_bytes());
                    }
                }
            });
        // SAFETY: restore exactly the calling thread's pre-spawn signal mask.
        unsafe {
            libc::pthread_sigmask(libc::SIG_SETMASK, &previous, std::ptr::null_mut());
        }
        workers.push(started?);
    }
    Ok(Pool {
        workers,
        send,
        in_flight: Arc::new(()),
    })
}

impl Vm {
    pub(super) fn start_lookup(&mut self, args: &[V]) -> Py {
        let query = Query::new(self, args)?;
        self.submit_io(Work::Lookup(query))
    }

    pub(super) fn start_file_read(&mut self, args: &[V]) -> Py {
        let fd = self.fd_from(&args[0])?;
        let offset =
            u64::try_from(args[1].as_i64()?).map_err(|_| value_error("negative file offset"))?;
        let count = usize::try_from(args[2].as_i64()?)
            .ok()
            .filter(|&n| n <= 16 * 1024 * 1024)
            .ok_or_else(|| value_error("invalid native read size"))?;
        let handle = self.file_handle(fd)?;
        let copy = handle
            .borrow()
            .as_ref()
            .ok_or_else(|| fd_error(libc::EBADF))?
            .try_clone()
            .map_err(os_error)?;
        self.submit_io(Work::ReadAt(copy, offset, count))
    }

    fn submit_io(&mut self, query: Work) -> Py {
        if self.io_workers.pool.is_none() {
            self.io_workers.pool = Some(workers().map_err(os_error)?);
        }
        // SAFETY: eventfd creates one owned descriptor with no input pointers.
        let raw = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        if raw < 0 {
            return Err(os_error(io::Error::last_os_error()));
        }
        let file = unsafe { File::from_raw_fd(raw) };
        let notify = Arc::new(file.try_clone().map_err(os_error)?);
        let (send, result) = mpsc::channel();
        let pool = self.io_workers.pool.as_ref().unwrap();
        pool.send
            .send(Job {
                query,
                send,
                signal: Arc::downgrade(&notify),
                _in_flight: pool.in_flight.clone(),
            })
            .map_err(|_| err("RuntimeError", "I/O worker pool has stopped"))?;
        let fd = self.remember_file(file);
        let handle = self.descriptors[&fd].clone();
        self.io_workers.next = self.io_workers.next.wrapping_add(1);
        let id = self.io_workers.next;
        self.io_workers.requests.insert(
            id,
            Pending {
                fd,
                handle,
                _signal: notify,
                result,
            },
        );
        Ok(V::tuple(vec![V::int(id), num(fd)]))
    }

    pub(super) fn finish_io(&mut self, ticket: &V, cancel: bool) -> Py {
        let id = ticket.as_i64()?;
        let Some(pending) = self.io_workers.requests.remove(&id) else {
            return if cancel {
                ok()
            } else {
                Err(value_error("unknown I/O request"))
            };
        };
        // Cancellation may race a completed lookup. The worker holds only a
        // duplicate eventfd. A reused descriptor is never signalled or closed.
        if self
            .descriptors
            .get(&pending.fd)
            .is_some_and(|old| Rc::ptr_eq(old, &pending.handle))
        {
            self.descriptors.remove(&pending.fd);
            pending.handle.borrow_mut().take();
        }
        if cancel {
            return ok();
        }
        let result = pending
            .result
            .try_recv()
            .map_err(|_| err("RuntimeError", "I/O result unavailable"))?;
        match result.map_err(os_error)? {
            Output::Lookup(answer) => address::reply(Ok(answer)),
            Output::Data(bytes) => Ok(V::bytes(bytes)),
        }
    }
}
