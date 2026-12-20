//! Linux child state transitions. Only terminal events that consume a
//! child's status retire its PID. A stop, a continued event, or WNOWAIT
//! leaves it available to subsequent calls from subprocess and os.
use super::*;
use std::io;

pub(super) const NAMES: &str = "wait waitpid wait3 wait4 waitid";
pub(super) fn init(attrs: &V) {
    export(attrs, "os", NAMES);
    macro_rules! flags {
        ($($key:ident),* $(,)?)=>{$(attrs.put(stringify!($key),V::int(i64::from(libc::$key)));)*}
    }
    flags!(
        P_ALL,
        P_PID,
        P_PGID,
        P_PIDFD,
        WSTOPPED,
        WEXITED,
        WCONTINUED,
        WNOWAIT,
        WNOHANG,
        WUNTRACED,
        CLD_EXITED,
        CLD_KILLED,
        CLD_DUMPED,
        CLD_TRAPPED,
        CLD_STOPPED,
        CLD_CONTINUED
    );
}

fn retry(vm: &mut Vm, mut wait: impl FnMut() -> i32) -> Py<i32> {
    loop {
        vm.check_signals()?;
        let result = wait();
        if result >= 0 {
            return Ok(result);
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(os_error(e));
        }
    }
}

impl Vm {
    pub(super) fn wait_child(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        let count = match n {
            "wait" => 0,
            "wait3" => 1,
            "waitid" => 3,
            _ => 2,
        };
        arity(n, args, count, count)?;
        let (who, options) = match args {
            [] => (-1, 0),
            [flags] => (-1, self.process_int(flags)?),
            [pid, flags] => (self.process_int(pid)?, self.process_int(flags)?),
            [kind, id, flags] => return self.wait_info(kind, id, flags),
            _ => unreachable!(),
        };
        let accounting = matches!(n, "wait3" | "wait4");
        let mut status = 0;
        // SAFETY: rusage contains only numeric fields. Linux leaves the
        // buffer untouched on WNOHANG without an event.
        let mut usage = unsafe { std::mem::zeroed::<libc::rusage>() };
        let pid = retry(self, || {
            // SAFETY: both outputs remain live until the wait returns.
            unsafe {
                if accounting {
                    libc::wait4(who, &mut status, options, &mut usage)
                } else {
                    libc::waitpid(who, &mut status, options)
                }
            }
        })?;
        if pid > 0 && (libc::WIFEXITED(status) || libc::WIFSIGNALED(status)) {
            self.children.remove(&pid);
            self.lineage.reaped(pid);
        }
        let mut result = vec![V::int(pid.into()), V::int(status.into())];
        if accounting {
            let cls = self.os_record_class("struct_rusage")?;
            result.push(self.call1(&cls, &resource::usage_values(&usage))?);
        }
        Ok(V::tuple(result))
    }

    fn wait_info(&mut self, kind: &V, id: &V, flags: &V) -> Py {
        let kind = self.process_int(kind)? as libc::idtype_t;
        let id = if kind == libc::P_PIDFD {
            let fd = self.fd_from(id)?;
            self.raw_descriptor(fd)? as libc::id_t
        } else {
            libc::id_t::try_from(self.index(id)?).map_err(|_| overflow("id out of range"))?
        };
        let flags = self.process_int(flags)?;
        // SAFETY: siginfo_t is a C record of scalar data. si_pid == 0
        // distinguishes a successful non-blocking wait without a child event.
        let mut info = unsafe { std::mem::zeroed::<libc::siginfo_t>() };
        // SAFETY: the kernel writes into the supplied, live record.
        retry(self, || unsafe { libc::waitid(kind, id, &mut info, flags) })?;
        // SAFETY: a successful waitid returns the SIGCHLD layout or no event.
        let (pid, uid, status) = unsafe { (info.si_pid(), info.si_uid(), info.si_status()) };
        if pid == 0 {
            return ok();
        }
        if flags & libc::WNOWAIT == 0
            && matches!(
                info.si_code,
                libc::CLD_EXITED | libc::CLD_KILLED | libc::CLD_DUMPED
            )
        {
            self.children.remove(&pid);
            self.lineage.reaped(pid);
        }
        self.os_record(
            "waitid_result",
            &[
                ("si_pid", V::int(pid.into())),
                ("si_uid", V::int(uid.into())),
                ("si_signo", V::int(info.si_signo.into())),
                ("si_status", V::int(status.into())),
                ("si_code", V::int(info.si_code.into())),
            ],
        )
    }
}
