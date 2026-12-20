use super::*;
mod accounts;
mod config;
mod control;
mod events;
mod execute;
mod fork;
mod metadata;
mod operations;
mod ownership;
mod pty;
mod sched;
mod session;
mod spawn;
mod statx;
mod terminal;
mod transfer;
mod vector;
mod wait;
mod xattr;
use std::{env, fs, path::PathBuf};

impl Vm {
    pub fn init_posix(&mut self, attrs: &V) -> Py {
        attrs.put("environ", self.environment_snapshot()?);
        export(
            attrs,
            "os",
            "putenv unsetenv _create_environ _getuser _getgroup",
        );
        attrs.put("defpath", V::str("/bin:/usr/bin"));
        attrs.put("name", V::str("posix"));
        attrs.put("linesep", V::str("\n"));
        self.init_os_extensions(attrs)?;
        terminal::init(attrs);
        transfer::init(attrs);
        xattr::init(attrs);
        control::init(attrs);
        config::init(attrs);
        execute::init(attrs);
        fork::init(attrs);
        spawn::init(attrs);
        wait::init(attrs);
        pty::init(attrs);
        sched::init(attrs);
        session::init(attrs);
        statx::init(attrs);
        vector::init(attrs);
        events::init(attrs);
        export(attrs, "os", ownership::NAMES);
        attrs.put("GRND_RANDOM", V::int(libc::GRND_RANDOM.into()));
        attrs.put("GRND_NONBLOCK", V::int(libc::GRND_NONBLOCK.into()));
        export(
            attrs,
            "os",
            "pidfd_open waitstatus_to_exitcode WIFSTOPPED WSTOPSIG WIFEXITED WEXITSTATUS WIFSIGNALED WTERMSIG WCOREDUMP WIFCONTINUED kill getcwd chdir isatty urandom getrandom times stat getpid fspath fsencode fsdecode pipe close read write dup set_blocking get_blocking uname",
        );
        for (key, val) in [
            ("sep", "/"),
            ("pathsep", ":"),
            ("curdir", "."),
            ("pardir", ".."),
            ("devnull", "/dev/null"),
        ] {
            attrs.put(key, V::str(val));
        }
        attrs.put("altsep", V::NONE);
        ok()
    }
    fn environment_snapshot(&mut self) -> Py {
        let out = V::dict();
        for (key, value) in env::vars_os() {
            self.put_item(
                &out,
                &V::bytes(key.into_encoded_bytes()),
                &V::bytes(value.into_encoded_bytes()),
            )?;
        }
        Ok(out)
    }
    fn environment_update(&mut self, name: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(name, kw)?;
        if name == "_create_environ" {
            arity(name, args, 0, 0)?;
            return self.environment_snapshot();
        }
        let count = if name == "putenv" { 2 } else { 1 };
        arity(name, args, count, count)?;
        let mut fields = Vec::new();
        let mut bytes = Vec::new();
        for arg in args {
            let raw = self.path(arg)?.into_os_string().into_encoded_bytes();
            let string = std::ffi::CString::new(raw.as_slice())
                .map_err(|_| value_error("embedded null byte"))?;
            fields.push(string);
            bytes.push(V::bytes(raw));
        }
        if fields[0].as_bytes().contains(&b'=') {
            return Err(value_error("illegal environment variable name"));
        }
        self.audit(&format!("os.{name}"), &bytes)?;
        // SAFETY: guest execution and all access to process environment are
        // single-threaded. setenv copies the value instead of borrowing it.
        let result = unsafe {
            if count == 2 {
                libc::setenv(fields[0].as_ptr(), fields[1].as_ptr(), 1)
            } else {
                libc::unsetenv(fields[0].as_ptr())
            }
        };
        if result != 0 {
            return Err(os_error(std::io::Error::last_os_error()));
        }
        ok()
    }
    pub fn os_builtin(&mut self, full: &str, args: &[V], kw: &Kw) -> Py {
        let n = full.rsplit('.').next().unwrap();
        if xattr::NAMES.split_whitespace().any(|name| name == n) {
            return self.xattr(n, args, kw);
        }
        if events::NAMES.split_whitespace().any(|name| name == n) {
            return self.event_call(n, args, kw);
        }
        if vector::NAMES.split_whitespace().any(|name| name == n) {
            return self.vector_io(n, args, kw);
        }
        if statx::NAMES.split_whitespace().any(|name| name == n) {
            return self.extended_stat(n, args, kw);
        }
        if sched::NAMES.split_whitespace().any(|name| name == n) {
            return self.schedule_call(n, args, kw);
        }
        if session::NAMES.split_whitespace().any(|name| name == n) {
            return self.session_call(n, args, kw);
        }
        if pty::NAMES.split_whitespace().any(|name| name == n) {
            return self.pty_operation(n, args, kw);
        }
        if wait::NAMES.split_whitespace().any(|name| name == n) {
            return self.wait_child(n, args, kw);
        }
        if spawn::NAMES.split_whitespace().any(|name| name == n) {
            return self.posix_spawn(n, args, kw);
        }
        if matches!(n, "fork" | "forkpty" | "register_at_fork") {
            return self.fork_operation(n, args, kw);
        }
        if execute::NAMES.split_whitespace().any(|name| name == n) {
            return self.exec_operation(n, args, kw);
        }
        if transfer::NAMES.split_whitespace().any(|name| name == n) {
            return self.transfer(n, args, kw);
        }
        if ownership::NAMES.split_whitespace().any(|name| name == n) {
            return self.ownership(n, args, kw);
        }
        if matches!(n, "sysconf" | "pathconf" | "fpathconf" | "confstr") {
            return self.configuration(n, args, kw);
        }
        if n == "_fcntl" {
            return self.control_file(args, kw);
        }
        if matches!(n, "openpty" | "device_encoding" | "ttyname" | "_terminal") {
            return self.terminal(n, args, kw);
        }
        if matches!(n, "_getuser" | "_getgroup") {
            return accounts::lookup(n == "_getgroup", args, kw);
        }
        if matches!(n, "putenv" | "unsetenv" | "_create_environ") {
            return self.environment_update(n, args, kw);
        }
        if matches!(
            n,
            "pidfd_open"
                | "waitstatus_to_exitcode"
                | "WIFSTOPPED"
                | "WSTOPSIG"
                | "WIFEXITED"
                | "WEXITSTATUS"
                | "WIFSIGNALED"
                | "WTERMSIG"
                | "WCOREDUMP"
                | "WIFCONTINUED"
                | "kill"
        ) {
            return self.child_operation(n, args, kw);
        }
        if n == "open" {
            return self.fd_open(args, kw);
        }
        if matches!(
            n,
            "fsync"
                | "fdatasync"
                | "fchmod"
                | "lseek"
                | "pread"
                | "pwrite"
                | "ftruncate"
                | "readinto"
                | "get_inheritable"
                | "set_inheritable"
        ) {
            no_kw(n, kw)?;
            return self.fd_extra(n, args);
        }
        if matches!(n, "stat" | "fstat" | "lstat" | "statvfs" | "fstatvfs") {
            return self.os_stat(n, args, kw);
        }
        if operations::EXTRA.split_whitespace().any(|x| x == n) {
            return self.os_extra(n, args, kw);
        }
        if n == "getrandom" {
            let [count, flags] = named(n, args, kw, ["size", "flags"], 1)?;
            let size = usize::try_from(self.index(count.unwrap())?)
                .map_err(|_| os_error(std::io::Error::from_raw_os_error(libc::EINVAL)))?;
            let flags = i32::try_from(flags.map(|v| self.index(v)).transpose()?.unwrap_or(0))
                .map_err(|_| overflow("flags out of range"))?;
            let mut bytes = Vec::new();
            bytes.py_reserve_exact(size)?;
            bytes.resize(size, 0);
            // SAFETY: the writable slice is size bytes and is never aliased.
            let used = unsafe { libc::getrandom(bytes.as_mut_ptr().cast(), size, flags as u32) };
            if used < 0 {
                return Err(os_error(std::io::Error::last_os_error()));
            }
            bytes.truncate(used as usize);
            return Ok(V::bytes(bytes));
        }
        no_kw(n, kw)?;
        if matches!(
            n,
            "pipe" | "close" | "read" | "write" | "dup" | "get_blocking" | "set_blocking"
        ) {
            return self.descriptor_call(n, args);
        }
        let count = usize::from(!matches!(n, "getcwd" | "getpid" | "uname" | "times"));
        arity(n, args, count, count)?;
        let first = args.first().cloned().unwrap_or_default();
        match n {
            "getcwd" => Ok(V::str(codec::os_decode(
                env::current_dir()
                    .map_err(os_error)?
                    .as_os_str()
                    .as_encoded_bytes(),
            ))),
            "getpid" => Ok(V::int(std::process::id().into())),
            "uname" => self.uname(),
            "times" => self.process_times(),
            "urandom" => {
                let len = usize::try_from(self.index(&first)?)
                    .map_err(|_| value_error("negative argument not allowed"))?;
                let mut out = vec![];
                out.py_reserve_exact(len)?;
                out.resize(len, 0);
                let mut remaining = out.as_mut_slice();
                while !remaining.is_empty() {
                    // SAFETY: remaining is an initialized, exclusive byte slice.
                    let n = unsafe {
                        libc::getrandom(remaining.as_mut_ptr().cast(), remaining.len(), 0)
                    };
                    if n < 0 {
                        let e = std::io::Error::last_os_error();
                        if e.kind() == std::io::ErrorKind::Interrupted {
                            continue;
                        }
                        return Err(os_error(e));
                    }
                    if n == 0 {
                        return Err(err("OSError", "no random bytes available"));
                    }
                    remaining = &mut remaining[n as usize..];
                }
                Ok(V::bytes(out))
            }
            "isatty" => {
                let fd = i32::try_from(self.index(&first)?)
                    .map_err(|_| overflow("file descriptor out of range"))?;
                Ok(V::bool(unsafe { libc::isatty(fd) } != 0))
            }
            "chdir" if first.storage().is_int() => self.transfer("fchdir", &[first], &Kw::new()),
            "chdir" => {
                let (filename, path) = self.path_argument(&first)?;
                env::set_current_dir(&path)
                    .map_err(|e| descriptors::filename_error(e, &filename))?;
                ok()
            }
            "fspath" => self.filesystem_path(&first),
            "fsencode" => {
                use std::os::unix::ffi::OsStrExt;
                Ok(V::bytes(self.path(&first)?.as_os_str().as_bytes().to_vec()))
            }
            "fsdecode" => {
                let value = self.filesystem_path(&first)?;
                if let Some(Obj::Bytes(b)) = value.storage().obj() {
                    Ok(V::str(codec::os_decode(b)))
                } else {
                    Ok(value)
                }
            }
            _ => Err(unsupported(full)),
        }
    }
}
