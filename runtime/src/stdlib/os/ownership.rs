use super::*;
use descriptors::{c_path, filename_error};
use std::io;

pub(super) const NAMES: &str =
    "chown lchown fchown getgrouplist getgroups getresuid getresgid getloadavg";

fn owner(id: i64, kind: &str) -> Py<u32> {
    if id == -1 {
        return Ok(u32::MAX);
    }
    u32::try_from(id).map_err(|_| overflow(format!("{kind} out of range")))
}

impl Vm {
    pub(super) fn ownership(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        if n == "getgrouplist" {
            arity(n, args, 2, 2)?;
            no_kw(n, kw)?;
            let name = args[0]
                .storage()
                .text()
                .ok_or_else(|| ty("user must be str"))?;
            let username = std::ffi::CString::new(name.as_bytes())
                .map_err(|_| value_error("embedded null byte"))?;
            let base = owner(self.index(&args[1])?, "gid")?;
            let mut groups = vec![0u32; 16];
            loop {
                let mut count = groups.len() as i32;
                // SAFETY: count initially describes the exact writable length.
                // A short buffer receives the required capacity in count.
                let n = unsafe {
                    libc::getgrouplist(username.as_ptr(), base, groups.as_mut_ptr(), &mut count)
                };
                if n >= 0 {
                    return Ok(V::list(
                        groups
                            .into_iter()
                            .take(n as usize)
                            .map(|g| V::int(g.into()))
                            .collect(),
                    ));
                }
                if count <= groups.len() as i32 {
                    return Err(os_error(io::Error::last_os_error()));
                }
                groups
                    .try_reserve_exact(count as usize - groups.len())
                    .map_err(|_| err("MemoryError", ""))?;
                groups.resize(count as usize, 0);
            }
        }
        if n.starts_with("get") {
            no_kw(n, kw)?;
            arity(n, args, 0, 0)?;
            // SAFETY: getgroups is called with the actual allocated capacity.
            // The other queries take three writable values of the declared type.
            unsafe {
                match n {
                    "getgroups" => {
                        let count = libc::getgroups(0, std::ptr::null_mut());
                        if count < 0 {
                            return Err(os_error(io::Error::last_os_error()));
                        }
                        let mut ids = vec![0; count as usize];
                        let used = libc::getgroups(count, ids.as_mut_ptr());
                        if used < 0 {
                            return Err(os_error(io::Error::last_os_error()));
                        }
                        return Ok(V::list(
                            ids.into_iter()
                                .take(used as usize)
                                .map(|id| V::int(id.into()))
                                .collect(),
                        ));
                    }
                    "getloadavg" => {
                        let mut load = [0.0; 3];
                        if libc::getloadavg(load.as_mut_ptr(), 3) != 3 {
                            return Err(err("OSError", "Load averages are unobtainable"));
                        }
                        return Ok(V::tuple(load.map(V::float).to_vec()));
                    }
                    _ => {
                        let (mut real, mut effective, mut saved) = (0, 0, 0);
                        let rc = if n == "getresuid" {
                            libc::getresuid(&mut real, &mut effective, &mut saved)
                        } else {
                            libc::getresgid(&mut real, &mut effective, &mut saved)
                        };
                        if rc < 0 {
                            return Err(os_error(io::Error::last_os_error()));
                        }
                        return Ok(V::tuple(
                            [real, effective, saved]
                                .map(|id| V::int(id.into()))
                                .to_vec(),
                        ));
                    }
                }
            }
        }
        arity(n, args, 0, 3)?;
        let (p, u, g, dir, follow) = if n == "chown" {
            let [p, u, g, d, f] = named(
                n,
                args,
                kw,
                ["path", "uid", "gid", "dir_fd", "follow_symlinks"],
                3,
            )?;
            (
                p,
                u,
                g,
                d,
                f.map(|v| self.truth(v)).transpose()?.unwrap_or(true),
            )
        } else {
            let [p, u, g] = named(
                n,
                args,
                kw,
                [if n == "fchown" { "fd" } else { "path" }, "uid", "gid"],
                3,
            )?;
            (p, u, g, None, true)
        };
        let uid = owner(self.index(u.unwrap())?, "uid")?;
        let gid = owner(self.index(g.unwrap())?, "gid")?;
        let target = p.unwrap();
        if n == "fchown" || n == "chown" && target.storage().is_int() {
            if dir.is_some_and(|v| !v.is_none()) || !follow {
                return Err(value_error("chown: invalid options for a file descriptor"));
            }
            let number = self.fd_from(target)?;
            let fd = self.raw_descriptor(number)?;
            // SAFETY: fd is owned by the VM, -1 means leave the field alone.
            if unsafe { libc::fchown(fd, uid, gid) } < 0 {
                return Err(os_error(io::Error::last_os_error()));
            }
        } else {
            let (filename, path) = self.path_argument(target)?;
            let file = c_path(&path)?;
            let fd = self.dir_fd(dir)?;
            let flags = if n == "lchown" || !follow {
                libc::AT_SYMLINK_NOFOLLOW
            } else {
                0
            };
            // SAFETY: file owns the NUL-terminated name throughout the call.
            if unsafe { libc::fchownat(fd, file.as_ptr(), uid, gid, flags) } < 0 {
                return Err(filename_error(io::Error::last_os_error(), &filename));
            }
        }
        ok()
    }
}
