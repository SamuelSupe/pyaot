//! stat records expose both their legacy integer tuple and named timestamps.
use super::*;
use descriptors::{c_path, filename_error};
use std::io;

impl Vm {
    pub(super) fn os_record_class(&mut self, name: &str) -> Py {
        if let Some(cls) = self.classes.get(name) {
            return Ok(cls.clone());
        }
        let records = self.import("_osrecords")?;
        let cls = self.get_attr(&records, name)?;
        self.classes.insert(name.to_string(), cls.clone());
        Ok(cls)
    }
    pub(super) fn os_record(&mut self, name: &str, fields: &[(&str, V)]) -> Py {
        let cls = self.os_record_class(name)?;
        let value = self.allocate_with_payload(
            &cls,
            V::tuple(fields.iter().map(|(_, v)| v.clone()).collect()),
        )?;
        let attrs = value.attrs().unwrap();
        for (key, v) in fields {
            attrs.put(key, v.clone())
        }
        Ok(value)
    }
    pub(super) fn process_times(&mut self) -> Py {
        let mut times = std::mem::MaybeUninit::<libc::tms>::uninit();
        // SAFETY: a successful times call fills all four clock counters.
        let (ticks, elapsed, t) = unsafe {
            let ticks = libc::sysconf(libc::_SC_CLK_TCK);
            let elapsed = libc::times(times.as_mut_ptr());
            if ticks <= 0 || elapsed == -1 {
                return Err(os_error(io::Error::last_os_error()));
            }
            (ticks as f64, elapsed, times.assume_init())
        };
        let seconds = |v: libc::clock_t| V::float(v as f64 / ticks);
        self.os_record(
            "times_result",
            &[
                ("user", seconds(t.tms_utime)),
                ("system", seconds(t.tms_stime)),
                ("children_user", seconds(t.tms_cutime)),
                ("children_system", seconds(t.tms_cstime)),
                ("elapsed", seconds(elapsed)),
            ],
        )
    }
    pub(super) fn uname(&mut self) -> Py {
        let mut data = std::mem::MaybeUninit::<libc::utsname>::uninit();
        // SAFETY: uname initializes its output on success. Linux guarantees
        // NUL termination of the five fields used below.
        let s = unsafe {
            if libc::uname(data.as_mut_ptr()) < 0 {
                return Err(os_error(io::Error::last_os_error()));
            }
            data.assume_init()
        };
        let value = |p: &[libc::c_char]| {
            V::str(unsafe { std::ffi::CStr::from_ptr(p.as_ptr()) }.to_string_lossy())
        };
        self.os_record(
            "uname_result",
            &[
                ("sysname", value(&s.sysname)),
                ("nodename", value(&s.nodename)),
                ("release", value(&s.release)),
                ("version", value(&s.version)),
                ("machine", value(&s.machine)),
            ],
        )
    }
    fn stat_record(&mut self, s: &libc::stat) -> Py {
        let record = self.os_record(
            "stat_result",
            &[
                ("st_mode", V::int(s.st_mode.into())),
                ("st_ino", V::big(s.st_ino.into())),
                ("st_dev", V::big(s.st_dev.into())),
                ("st_nlink", V::big(s.st_nlink.into())),
                ("st_uid", V::int(s.st_uid.into())),
                ("st_gid", V::int(s.st_gid.into())),
                ("st_size", V::int(s.st_size)),
                ("st_atime", V::int(s.st_atime)),
                ("st_mtime", V::int(s.st_mtime)),
                ("st_ctime", V::int(s.st_ctime)),
            ],
        )?;
        let attrs = record.attrs().unwrap();
        for (key, secs, ns) in [
            ("st_atime", s.st_atime, s.st_atime_nsec),
            ("st_mtime", s.st_mtime, s.st_mtime_nsec),
            ("st_ctime", s.st_ctime, s.st_ctime_nsec),
        ] {
            attrs.put(key, V::float(secs as f64 + ns as f64 / 1e9));
            attrs.put(
                &format!("{key}_ns"),
                V::big(BigInt::from(secs) * 1_000_000_000 + ns),
            );
        }
        attrs.put("st_blksize", V::big(s.st_blksize.into()));
        attrs.put("st_blocks", V::big(s.st_blocks.into()));
        attrs.put("st_rdev", V::big(s.st_rdev.into()));
        Ok(record)
    }
    pub fn os_stat(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        let (input, dir, follow) = if n == "stat" || n == "lstat" {
            arity(n, args, 0, 1)?;
            if n == "lstat" {
                keywords(n, kw, &["path", "dir_fd"])?;
            }
            let [p, dir, follow] = named(n, args, kw, ["path", "dir_fd", "follow_symlinks"], 1)?;
            let follow = if n == "lstat" {
                false
            } else {
                follow.map(|v| self.truth(v)).transpose()?.unwrap_or(true)
            };
            (p.unwrap(), dir, follow)
        } else {
            arity(n, args, 1, 1)?;
            no_kw(n, kw)?;
            (&args[0], None, true)
        };
        let fd = if matches!(n, "fstat" | "fstatvfs") || (n != "lstat" && input.storage().is_int())
        {
            if dir.is_some_and(|v| !v.is_none()) {
                return Err(value_error("cannot specify dir_fd without matching path"));
            }
            if !follow {
                return Err(value_error("cannot use fd and follow_symlinks together"));
            }
            let number = self.fd_from(input.storage())?;
            // fstat is also used to find an unoccupied slot before dup2.
            // Report descriptors reserved by the runtime as occupied without
            // adopting them or granting close, read or write access. Probing
            // standard streams must not allocate another descriptor.
            Some(
                if (0..=2).contains(&number) && self.descriptors.contains_key(&number) {
                    self.raw_descriptor(number)?
                } else {
                    number
                },
            )
        } else {
            None
        };
        let (filename, path) = if fd.is_none() {
            self.native_path_argument(input, n != "lstat")?
        } else {
            (V::NONE, PathBuf::new())
        };
        if fd.is_none()
            && n != "statvfs"
            && dir.is_none_or(V::is_none)
            && !self.program.resources.is_empty()
            && (self.resource(&path).is_some()
                || (!path.exists() && !self.resource_children(&path).is_empty()))
        {
            let data = self.resource(&path);
            // SAFETY: Linux stat consists of integer fields and padding.
            let mut entry: libc::stat = unsafe { std::mem::zeroed() };
            entry.st_mode = if data.is_some() {
                libc::S_IFREG | 0o444
            } else {
                libc::S_IFDIR | 0o555
            };
            entry.st_nlink = 1;
            entry.st_size = data.map_or(0, <[u8]>::len) as i64;
            entry.st_dev = u64::MAX;
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            files::absolute(&path).map_err(os_error)?.hash(&mut hasher);
            entry.st_ino = hasher.finish();
            return self.stat_record(&entry);
        }
        let c = c_path(&path)?;
        let error = || {
            let e = io::Error::last_os_error();
            if fd.is_none() {
                filename_error(e, &filename)
            } else {
                os_error(e)
            }
        };
        if matches!(n, "statvfs" | "fstatvfs") {
            let mut out = std::mem::MaybeUninit::<libc::statvfs>::uninit();
            // SAFETY: writable storage, live descriptor/path. Read only after success.
            let code = unsafe {
                match fd {
                    Some(fd) => libc::fstatvfs(fd, out.as_mut_ptr()),
                    None => libc::statvfs(c.as_ptr(), out.as_mut_ptr()),
                }
            };
            if code < 0 {
                return Err(error());
            }
            let s = unsafe { out.assume_init() };
            let value = self.os_record(
                "statvfs_result",
                &[
                    ("f_bsize", V::big(s.f_bsize.into())),
                    ("f_frsize", V::big(s.f_frsize.into())),
                    ("f_blocks", V::big(s.f_blocks.into())),
                    ("f_bfree", V::big(s.f_bfree.into())),
                    ("f_bavail", V::big(s.f_bavail.into())),
                    ("f_files", V::big(s.f_files.into())),
                    ("f_ffree", V::big(s.f_ffree.into())),
                    ("f_favail", V::big(s.f_favail.into())),
                    ("f_flag", V::big(s.f_flag.into())),
                    ("f_namemax", V::big(s.f_namemax.into())),
                ],
            )?;
            value
                .attrs()
                .unwrap()
                .put("f_fsid", V::big(s.f_fsid.into()));
            return Ok(value);
        }
        let base = self.dir_fd(dir)?;
        let flags = if follow { 0 } else { libc::AT_SYMLINK_NOFOLLOW };
        let mut out = std::mem::MaybeUninit::<libc::stat>::uninit();
        // SAFETY: the buffer is correctly aligned and initialized by a successful call.
        let code = unsafe {
            match fd {
                Some(fd) => libc::fstat(fd, out.as_mut_ptr()),
                None => libc::fstatat(base, c.as_ptr(), out.as_mut_ptr(), flags),
            }
        };
        if code < 0 {
            return Err(error());
        }
        self.stat_record(&unsafe { out.assume_init() })
    }
}
