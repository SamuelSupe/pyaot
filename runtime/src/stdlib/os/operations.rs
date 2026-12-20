use super::*;
use descriptors::{c_path, filename_error};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirEntryExt;

pub(super) const EXTRA: &str = "getuid geteuid getgid getegid getppid getpgrp getsid getpgid getcwdb cpu_count umask access chmod utime link symlink readlink strerror scandir_names listdir rename replace remove unlink rmdir mkdir mkfifo mknod";
fn int(n: impl Into<i64>) -> V {
    V::int(n.into())
}
fn timestamp(vm: &mut Vm, value: &V, nano: bool) -> Py<libc::timespec> {
    let (seconds, ns) = if nano {
        use num_integer::Integer;
        let (s, ns) = value
            .integer()
            .ok_or_else(|| ty("nanoseconds must be integers"))?
            .div_mod_floor(&1_000_000_000.into());
        (
            s.to_i64()
                .ok_or_else(|| overflow("timestamp out of range"))?,
            ns.to_i64().unwrap(),
        )
    } else {
        let time = vm.real(value)?;
        if !time.is_finite() || time >= -(i64::MIN as f64) || time < i64::MIN as f64 {
            return Err(overflow("timestamp out of range"));
        }
        let fraction = ((time - time.floor()) * 1e9)
            .floor()
            .clamp(0.0, 999_999_999.0);
        (time.floor() as i64, fraction as i64)
    };
    Ok(libc::timespec {
        tv_sec: seconds,
        tv_nsec: ns,
    })
}
fn check(rc: i32, path: &V) -> Py {
    if rc < 0 {
        Err(filename_error(io::Error::last_os_error(), path))
    } else {
        ok()
    }
}
fn path_bytes(s: &std::ffi::OsStr, bytes: bool) -> V {
    if bytes {
        V::bytes(s.as_bytes().to_vec())
    } else {
        V::str(codec::os_decode(s.as_bytes()))
    }
}
impl Vm {
    pub(super) fn init_os_extensions(&mut self, attrs: &V) -> Py<()> {
        export(attrs, "os", EXTRA);
        export(
            attrs,
            "os",
            "fstat lstat statvfs fstatvfs open fsync fdatasync ftruncate fchmod lseek pread pwrite readinto get_inheritable set_inheritable",
        );
        for n in [
            "stat_result",
            "statvfs_result",
            "uname_result",
            "times_result",
            "waitid_result",
            "statx_result",
            "sched_param",
        ] {
            attrs.put(n, self.os_record_class(n)?);
        }
        attrs.put("error", self.classes["OSError"].clone());
        macro_rules! flags{
            ($($flag:ident),* $(,)?)=>{$(attrs.put(stringify!($flag),int(libc::$flag));)*}
        }
        flags!(
            O_RDONLY,
            O_WRONLY,
            O_RDWR,
            O_APPEND,
            O_CREAT,
            O_EXCL,
            O_TRUNC,
            O_CLOEXEC,
            O_DIRECTORY,
            O_NOFOLLOW,
            O_SYNC,
            O_DSYNC,
            O_NONBLOCK,
            O_NOCTTY,
            O_TMPFILE,
            O_PATH,
            O_DIRECT,
            O_NOATIME,
            O_NDELAY,
            O_LARGEFILE,
            O_ACCMODE,
            RTLD_LAZY,
            RTLD_NOW,
            RTLD_GLOBAL,
            RTLD_LOCAL,
            RTLD_DEEPBIND,
            RTLD_NODELETE,
            RTLD_NOLOAD,
            F_OK,
            R_OK,
            W_OK,
            X_OK,
            SEEK_SET,
            SEEK_CUR,
            SEEK_END,
            SEEK_HOLE,
            SEEK_DATA
        );
        for (key, n) in [
            ("ST_RDONLY", 1),
            ("ST_NOSUID", 2),
            ("ST_NODEV", 4),
            ("ST_NOEXEC", 8),
            ("ST_SYNCHRONOUS", 16),
            ("ST_MANDLOCK", 64),
            ("ST_WRITE", 128),
            ("ST_APPEND", 256),
            ("ST_NOATIME", 1024),
            ("ST_NODIRATIME", 2048),
            ("ST_RELATIME", 4096),
        ] {
            attrs.put(key, V::int(n))
        }
        Ok(())
    }
    pub fn os_extra(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        if matches!(n, "getsid" | "getpgid") {
            arity(n, args, 1, 1)?;
            no_kw(n, kw)?;
            let pid = i32::try_from(self.index(&args[0])?)
                .map_err(|_| overflow("process id out of range"))?;
            // SAFETY: both calls accept an integer pid and return an identifier.
            let id = unsafe {
                if n == "getsid" {
                    libc::getsid(pid)
                } else {
                    libc::getpgid(pid)
                }
            };
            if id < 0 {
                return Err(os_error(io::Error::last_os_error()));
            }
            return Ok(int(id));
        }
        if matches!(
            n,
            "getuid"
                | "geteuid"
                | "getgid"
                | "getegid"
                | "getppid"
                | "getpgrp"
                | "getcwdb"
                | "cpu_count"
        ) {
            arity(n, args, 0, 0)?;
            no_kw(n, kw)?;
            // SAFETY: these identity queries have no arguments or preconditions.
            return Ok(unsafe {
                match n {
                    "getuid" => int(libc::getuid()),
                    "geteuid" => int(libc::geteuid()),
                    "getgid" => int(libc::getgid()),
                    "getegid" => int(libc::getegid()),
                    "getppid" => int(libc::getppid()),
                    "getpgrp" => int(libc::getpgrp()),
                    "cpu_count" => {
                        let count = libc::sysconf(libc::_SC_NPROCESSORS_ONLN);
                        if count < 1 { V::NONE } else { int(count) }
                    }
                    _ => path_bytes(env::current_dir().map_err(os_error)?.as_os_str(), true),
                }
            });
        }
        if n == "umask" {
            arity(n, args, 1, 1)?;
            no_kw(n, kw)?;
            let mask = i32::try_from(self.index(&args[0])?)
                .map_err(|_| overflow("Python int too large to convert to C int"))?;
            // SAFETY: umask changes only this process and returns the previous mask.
            return Ok(int(unsafe { libc::umask(mask as libc::mode_t) }));
        }
        if n == "strerror" {
            arity(n, args, 1, 1)?;
            no_kw(n, kw)?;
            let code = self.fd_from(&args[0])?;
            let message = io::Error::from_raw_os_error(code).to_string();
            return Ok(V::str(
                message
                    .strip_suffix(&format!(" (os error {code})"))
                    .unwrap_or(&message),
            ));
        }
        if matches!(n, "listdir" | "scandir_names") {
            let [arg] = named(n, args, kw, ["path"], 0)?;
            let first = match arg.filter(|v| !v.is_none()) {
                Some(v) if v.storage().is_int() => v.clone(),
                Some(v) => self.filesystem_path(v)?,
                None => V::str("."),
            };
            let bytes = matches!(first.storage().obj(), Some(Obj::Bytes(_)));
            self.audit(
                if n == "listdir" {
                    "os.listdir"
                } else {
                    "os.scandir"
                },
                std::slice::from_ref(&first),
            )?;
            let p = if first.storage().is_int() {
                let raw = self.dir_fd(Some(first.storage()))?;
                PathBuf::from(format!("/proc/self/fd/{raw}"))
            } else {
                self.path(&first)?
            };
            let entry_value = |name: &std::ffi::OsStr, ino: Option<u64>| {
                let value = path_bytes(name, bytes);
                if n == "listdir" {
                    value
                } else {
                    V::tuple(vec![
                        value,
                        ino.map(|id| V::big(id.into())).unwrap_or(V::NONE),
                    ])
                }
            };
            let mut children = self.resource_children(&p);
            let mut names = vec![];
            match fs::read_dir(&p) {
                Ok(entries) => {
                    for entry in entries {
                        let entry = entry.map_err(os_error)?;
                        let name = entry.file_name();
                        if let Some(s) = name.to_str() {
                            children.remove(s);
                        }
                        names.push(entry_value(&name, Some(entry.ino())));
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound && !children.is_empty() => {}
                Err(e) => return Err(filename_error(e, &first)),
            }
            names.extend(children.iter().map(|s| entry_value(s.as_ref(), None)));
            return Ok(V::list(names));
        }
        if n == "mknod" {
            arity(n, args, 0, 3)?;
            let [input, mode, device, dir] =
                named(n, args, kw, ["path", "mode", "device", "dir_fd"], 1)?;
            let (filename, path) = self.path_argument(input.unwrap())?;
            let c = c_path(&path)?;
            let mode = i32::try_from(mode.map(|v| self.index(v)).transpose()?.unwrap_or(0o600))
                .map_err(|_| overflow("mode out of range"))?;
            let device = if let Some(v) = device {
                let number = self.index_integer(v)?;
                if number == BigInt::from(-1) {
                    u64::MAX
                } else {
                    number
                        .to_u64()
                        .ok_or_else(|| overflow("device number out of range"))?
                }
            } else {
                0
            };
            let base = self.dir_fd(dir)?;
            // SAFETY: path is NUL-terminated and all other arguments are scalars.
            return check(
                unsafe { libc::mknodat(base, c.as_ptr(), mode as libc::mode_t, device) },
                &filename,
            );
        }
        if matches!(n, "rename" | "replace" | "link" | "symlink") {
            if args.len() > if n == "symlink" { 3 } else { 2 } {
                return Err(ty("too many positional arguments"));
            }
            let names = if n == "symlink" {
                ["src", "dst", "target_is_directory", "dir_fd", "_unused"]
            } else {
                ["src", "dst", "src_dir_fd", "dst_dir_fd", "follow_symlinks"]
            };
            let [a, b, c, d, e] = named(n, args, kw, names, 2)?;
            if n != "link" && e.is_some() {
                return Err(ty(format!("{n}() unexpected keyword argument")));
            }
            let (first, src) = self.path_argument(a.unwrap())?;
            let (second, dst) = self.path_argument(b.unwrap())?;
            let x = c_path(&src)?;
            let y = c_path(&dst)?;
            let follow = e.map(|v| self.truth(v)).transpose()?.unwrap_or(true);
            let df = self.dir_fd(d)?;
            let sf = if n == "symlink" {
                libc::AT_FDCWD
            } else {
                self.dir_fd(c)?
            };
            // SAFETY: both C strings are owned for the duration of the syscall.
            let status = unsafe {
                match n {
                    "symlink" => libc::symlinkat(x.as_ptr(), df, y.as_ptr()),
                    "link" => libc::linkat(
                        sf,
                        x.as_ptr(),
                        df,
                        y.as_ptr(),
                        if follow { libc::AT_SYMLINK_FOLLOW } else { 0 },
                    ),
                    _ => libc::renameat(sf, x.as_ptr(), df, y.as_ptr()),
                }
            };
            if status < 0 {
                let ex = filename_error(io::Error::last_os_error(), &first);
                ex.fault().unwrap().members().put("filename2", second);
                return Err(ex);
            }
            return ok();
        }
        let allowed: &[&str] = match n {
            "utime" => &["path", "times", "ns", "dir_fd", "follow_symlinks"],
            "access" => &["path", "mode", "dir_fd", "effective_ids", "follow_symlinks"],
            "chmod" => &["path", "mode", "dir_fd", "follow_symlinks"],
            "mkdir" | "mkfifo" => &["path", "mode", "dir_fd"],
            _ => &["path", "dir_fd"],
        };
        keywords(n, kw, allowed)?;
        arity(
            n,
            args,
            0,
            if matches!(n, "mkdir" | "mkfifo" | "chmod" | "utime" | "access") {
                2
            } else {
                1
            },
        )?;
        if allowed
            .iter()
            .take(args.len())
            .any(|key| kw.contains_key(*key))
        {
            return Err(ty(format!("{n}() got multiple values for an argument")));
        }
        let value = args
            .first()
            .or_else(|| kw.get("path"))
            .ok_or_else(|| ty("missing required path"))?;
        let param = args.get(1).or_else(|| kw.get(allowed[1]));
        let follow = kw
            .get("follow_symlinks")
            .map(|v| self.truth(v))
            .transpose()?
            .unwrap_or(true);
        let flags = if follow { 0 } else { libc::AT_SYMLINK_NOFOLLOW };
        let dir = kw.get("dir_fd");
        let fd = matches!(n, "chmod" | "utime") && value.storage().is_int();
        if fd && (!follow || dir.is_some_and(|x| !x.is_none())) {
            return Err(value_error(
                "invalid combination of file descriptor and path options",
            ));
        }
        let (filename, p) = if fd {
            (V::NONE, PathBuf::new())
        } else {
            self.path_argument(value)?
        };
        let c = c_path(&p)?;
        let base = self.dir_fd(dir)?;
        match n {
            "chmod" | "mkdir" | "mkfifo" | "access" => {
                let mode = if let Some(v) = param {
                    self.index(v)? as libc::mode_t
                } else if matches!(n, "mkdir" | "mkfifo") {
                    0o777
                } else {
                    return Err(ty("missing required mode"));
                };
                if n == "access" {
                    let effective = kw
                        .get("effective_ids")
                        .map(|v| self.truth(v))
                        .transpose()?
                        .unwrap_or(false);
                    let flags = flags | if effective { libc::AT_EACCESS } else { 0 };
                    // SAFETY: c is NUL-terminated, all other arguments are integers.
                    return Ok(V::bool(
                        unsafe { libc::faccessat(base, c.as_ptr(), mode as i32, flags) } == 0,
                    ));
                }
                if fd {
                    return self.fd_extra("fchmod", &[value.clone(), int(mode)]);
                }
                // SAFETY: c is NUL-terminated, all other arguments are integers.
                let status = unsafe {
                    if n == "chmod" {
                        libc::fchmodat(base, c.as_ptr(), mode, flags)
                    } else if n == "mkfifo" {
                        libc::mkfifoat(base, c.as_ptr(), mode)
                    } else {
                        libc::mkdirat(base, c.as_ptr(), mode)
                    }
                };
                if status < 0
                    && n == "chmod"
                    && !follow
                    && io::Error::last_os_error().raw_os_error() == Some(libc::EOPNOTSUPP)
                {
                    return Err(err(
                        "NotImplementedError",
                        "chmod: follow_symlinks unavailable on this platform",
                    ));
                }
                check(status, &filename)
            }
            "remove" | "unlink" | "rmdir" => {
                let flags = if n == "rmdir" { libc::AT_REMOVEDIR } else { 0 };
                // SAFETY: the C path remains valid and the descriptor is an integer.
                check(
                    unsafe { libc::unlinkat(base, c.as_ptr(), flags) },
                    &filename,
                )
            }
            "readlink" => {
                let mut buf = vec![0u8; 256];
                loop {
                    // SAFETY: the writable vector contains exactly the advertised capacity.
                    let rc = unsafe {
                        libc::readlinkat(base, c.as_ptr(), buf.as_mut_ptr().cast(), buf.len())
                    };
                    if rc < 0 {
                        return Err(filename_error(io::Error::last_os_error(), &filename));
                    }
                    if (rc as usize) < buf.len() {
                        return Ok(path_bytes(
                            std::ffi::OsStr::from_bytes(&buf[..rc as usize]),
                            matches!(filename.storage().obj(), Some(Obj::Bytes(_))),
                        ));
                    }
                    let size = buf.len();
                    buf.py_reserve_exact(size)?;
                    buf.resize(size * 2, 0);
                }
            }
            "utime" => {
                let ns = kw.get("ns");
                if ns.is_some() && param.is_some_and(|v| !v.is_none()) {
                    return Err(value_error(
                        "utime: specify either 'times' or 'ns' but not both",
                    ));
                }
                let times = if let Some(v) = ns.or(param.filter(|v| !v.is_none())) {
                    let Some(Obj::Tuple(items)) = v.storage().obj() else {
                        return Err(ty("utime: expected a tuple"));
                    };
                    if items.len() != 2 {
                        return Err(ty("utime: expected a pair of times"));
                    }
                    Some([
                        timestamp(self, &items[0], ns.is_some())?,
                        timestamp(self, &items[1], ns.is_some())?,
                    ])
                } else {
                    None
                };
                let ptr = times.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
                // SAFETY: times is null (now) or points to a pair of live timespecs.
                let rc = if fd {
                    let raw = self.dir_fd(Some(value))?;
                    unsafe { libc::futimens(raw, ptr) }
                } else {
                    unsafe { libc::utimensat(base, c.as_ptr(), ptr, flags) }
                };
                check(rc, &filename)
            }
            _ => Err(unsupported(n)),
        }
    }
}
