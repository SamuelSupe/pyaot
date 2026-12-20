//! POSIX spawn for os and subprocess. Python conversions and audit hooks run
//! before the final descriptor check. No VM state is accessed in the child.
use super::*;
mod checked;
use descriptors::{c_path, filename_error};
use std::{collections::HashSet, ffi::CString, io, mem::MaybeUninit, os::fd::AsRawFd, ptr};

pub(super) const NAMES: &str = "posix_spawn posix_spawnp";
const OPEN: i32 = 0;
const CLOSE: i32 = 1;
const DUP2: i32 = 2;
const CLOSEFROM: i32 = 3;

pub(super) fn init(attrs: &V) {
    export(attrs, "os", NAMES);
    for (key, code) in [
        ("OPEN", OPEN),
        ("CLOSE", CLOSE),
        ("DUP2", DUP2),
        ("CLOSEFROM", CLOSEFROM),
    ] {
        attrs.put(&format!("POSIX_SPAWN_{key}"), V::int(code.into()));
    }
}

fn check(rc: i32) -> Py<()> {
    if rc == 0 {
        Ok(())
    } else {
        Err(os_error(io::Error::from_raw_os_error(rc)))
    }
}

struct Attributes(libc::posix_spawnattr_t);
impl Attributes {
    fn new() -> Py<Self> {
        let mut attr = MaybeUninit::uninit();
        // SAFETY: success initializes the opaque record with default values.
        unsafe {
            check(libc::posix_spawnattr_init(attr.as_mut_ptr()))?;
            Ok(Self(attr.assume_init()))
        }
    }
}
impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: new initializes the record and we have unique ownership.
        unsafe {
            libc::posix_spawnattr_destroy(&mut self.0);
        }
    }
}

struct Actions(libc::posix_spawn_file_actions_t);
impl Actions {
    fn new() -> Py<Self> {
        let mut actions = MaybeUninit::uninit();
        // SAFETY: the record is read only after successful initialization.
        unsafe {
            check(libc::posix_spawn_file_actions_init(actions.as_mut_ptr()))?;
            Ok(Self(actions.assume_init()))
        }
    }
}
impl Drop for Actions {
    fn drop(&mut self) {
        // SAFETY: the initialized list is destroyed exactly once.
        unsafe {
            libc::posix_spawn_file_actions_destroy(&mut self.0);
        }
    }
}

enum Action {
    Open(i32, CString, i32, libc::mode_t),
    Close(i32),
    Dup2(i32, i32),
    CloseFrom(i32),
}

pub(super) fn pointers(values: &[CString]) -> Vec<*mut libc::c_char> {
    values
        .iter()
        .map(|v| v.as_ptr().cast_mut())
        .chain([ptr::null_mut()])
        .collect()
}

impl Vm {
    fn spawn_actions(&mut self, values: &V) -> Py<Vec<Action>> {
        let mut result = vec![];
        for item in self.collect_iter(values)? {
            let Some(Obj::Tuple(tuple)) = item.storage().obj() else {
                return Err(ty("Each file_actions element must be a non-empty tuple"));
            };
            let Some((tag, tail)) = tuple.split_first() else {
                return Err(ty("Each file_actions element must be a non-empty tuple"));
            };
            let tag = self.process_int(tag)?;
            result.push(match (tag, tail) {
                (OPEN, [fd, path, flags, mode]) => {
                    let fd = self.process_int(fd)?;
                    let path = c_path(&self.path(path)?)?;
                    Action::Open(
                        fd,
                        path,
                        self.process_int(flags)?,
                        self.index(mode)? as libc::mode_t,
                    )
                }
                (CLOSE, [fd]) => Action::Close(self.process_int(fd)?),
                (DUP2, [a, b]) => Action::Dup2(self.process_int(a)?, self.process_int(b)?),
                (CLOSEFROM, [low]) => Action::CloseFrom(self.process_int(low)?),
                (OPEN, _) => return Err(ty("A open file_action tuple must have 5 elements")),
                (CLOSE, _) => return Err(ty("A close file_action tuple must have 2 elements")),
                (DUP2, _) => return Err(ty("A dup2 file_action tuple must have 3 elements")),
                (CLOSEFROM, _) => {
                    return Err(ty("A closefrom file_action tuple must have 2 elements"));
                }
                _ => return Err(ty("Unknown file_actions identifier")),
            })
        }
        Ok(result)
    }

    fn validate_actions(&self, requested: &[Action]) -> Py<()> {
        if requested.is_empty() {
            return Ok(());
        }
        // Validate descriptor arguments against libc’s platform limits.
        let mut result = Actions::new()?;
        // Actions are sequential. A dup may refer to a descriptor opened by
        // an earlier action, but never to a private runtime descriptor.
        let mut visible: HashSet<i32> = (0..=2).collect();
        for (&id, handle) in &self.descriptors {
            if id <= 2 {
                if handle.borrow().is_none() {
                    visible.remove(&id);
                }
            } else if handle
                .borrow()
                .as_ref()
                .is_some_and(|f| f.as_raw_fd() == id)
            {
                visible.insert(id);
            }
        }
        for action in requested {
            let out = &mut result.0;
            // SAFETY: actions are recorded in an initialized list. Strings
            // backing addopen stay alive through the spawn call.
            unsafe {
                match *action {
                    Action::Open(fd, ref path, flags, mode) => {
                        check(libc::posix_spawn_file_actions_addopen(
                            out,
                            fd,
                            path.as_ptr(),
                            flags,
                            mode,
                        ))?;
                        visible.insert(fd);
                    }
                    Action::Close(fd) => {
                        check(libc::posix_spawn_file_actions_addclose(out, fd))?;
                        visible.remove(&fd);
                    }
                    Action::Dup2(src, dst) => {
                        if !visible.contains(&src) {
                            return Err(os_error(io::Error::from_raw_os_error(libc::EBADF)));
                        }
                        check(libc::posix_spawn_file_actions_adddup2(out, src, dst))?;
                        visible.insert(dst);
                    }
                    Action::CloseFrom(low) => {
                        check(libc::posix_spawn_file_actions_addclosefrom_np(out, low))?;
                        visible.retain(|fd| *fd < low);
                    }
                }
            }
        }
        Ok(())
    }

    fn spawn_attributes(&mut self, kw: &Kw) -> Py<Attributes> {
        let mut attr = Attributes::new()?;
        let mut flags = 0;
        let out = &mut attr.0;
        if let Some(group) = kw.get("setpgroup").filter(|g| !g.is_none()) {
            let group = self.process_int(group)?;
            // SAFETY: all setters in this method copy their inputs into
            // the initialized attributes record, owned until spawn returns.
            check(unsafe { libc::posix_spawnattr_setpgroup(out, group) })?;
            flags |= libc::POSIX_SPAWN_SETPGROUP;
        }
        if let Some(value) = kw.get("resetids")
            && self.truth(value)?
        {
            flags |= libc::POSIX_SPAWN_RESETIDS;
        }
        if let Some(value) = kw.get("setsid")
            && self.truth(value)?
        {
            flags |= i32::from(libc::POSIX_SPAWN_SETSID);
        }
        if let Some(mask) = kw.get("setsigmask") {
            let set = self.make_sigset(mask)?;
            check(unsafe { libc::posix_spawnattr_setsigmask(out, &set) })?;
            flags |= libc::POSIX_SPAWN_SETSIGMASK;
        }
        if let Some(defaults) = kw.get("setsigdef") {
            let set = self.make_sigset(defaults)?;
            check(unsafe { libc::posix_spawnattr_setsigdefault(out, &set) })?;
            flags |= libc::POSIX_SPAWN_SETSIGDEF;
        }
        if let Some(scheduler) = kw.get("scheduler").filter(|v| !v.is_none()) {
            let Some(Obj::Tuple(pair)) = scheduler.storage().obj() else {
                return Err(ty("scheduler must be a tuple or None"));
            };
            let [policy, value] = &pair[..] else {
                return Err(ty("A scheduler tuple must have two elements"));
            };
            let param = self.schedule_param(value)?;
            if !policy.is_none() {
                let policy = self.process_int(policy)?;
                check(unsafe { libc::posix_spawnattr_setschedpolicy(out, policy) })?;
                flags |= libc::POSIX_SPAWN_SETSCHEDULER;
            }
            check(unsafe { libc::posix_spawnattr_setschedparam(out, &param) })?;
            flags |= libc::POSIX_SPAWN_SETSCHEDPARAM;
        }
        check(unsafe { libc::posix_spawnattr_setflags(out, flags as libc::c_short) })?;
        Ok(attr)
    }

    pub(super) fn spawn_env(&mut self, env: &V) -> Py<Vec<CString>> {
        let mut result = vec![];
        let mut add = |key: Vec<u8>, value: Vec<u8>| -> Py<()> {
            if key.is_empty() || key[1..].contains(&b'=') {
                return Err(value_error("illegal environment variable name"));
            }
            let mut item = key;
            item.push(b'=');
            item.extend(value);
            result.push(CString::new(item).map_err(|_| value_error("embedded null byte"))?);
            Ok(())
        };
        if env.is_none() {
            for (key, value) in std::env::vars_os() {
                add(key.into_encoded_bytes(), value.into_encoded_bytes())?;
            }
        } else {
            let mapping = V::dict();
            self.merge_entries(&mapping, env, false, true)?;
            for (_, key, value) in mapping.map()?.known_entries() {
                add(
                    self.path(&key)?.into_os_string().into_encoded_bytes(),
                    self.path(&value)?.into_os_string().into_encoded_bytes(),
                )?;
            }
        }
        Ok(result)
    }

    pub(super) fn exec_argv(&mut self, name: &str, argv: &V) -> Py<Vec<CString>> {
        if !matches!(argv.storage().obj(), Some(Obj::List(_) | Obj::Tuple(_))) {
            return Err(ty(format!("{name}: argv must be a tuple or list")));
        }
        let argv = self
            .argv(argv)?
            .into_iter()
            .map(|v| {
                CString::new(v.into_encoded_bytes()).map_err(|_| value_error("embedded null byte"))
            })
            .collect::<Py<Vec<_>>>()?;
        let Some(program) = argv.first() else {
            return Err(value_error(format!("{name}: argv must not be empty")));
        };
        if program.as_bytes().is_empty() {
            return Err(value_error(format!(
                "{name}: argv first element cannot be empty"
            )));
        }
        Ok(argv)
    }

    pub(super) fn posix_spawn(&mut self, name: &str, args: &[V], kw: &Kw) -> Py {
        arity(name, args, 3, 3)?;
        keywords(
            name,
            kw,
            &[
                "file_actions",
                "setpgroup",
                "resetids",
                "setsid",
                "setsigmask",
                "setsigdef",
                "scheduler",
            ],
        )?;
        let [file, argv, env] = args else {
            unreachable!()
        };
        let (filename, path) = self.path_argument(file)?;
        let path = c_path(&path)?;
        let argv = self.exec_argv(name, argv)?;
        let environ = self.spawn_env(env)?;
        let actions = if let Some(list) = kw.get("file_actions").filter(|v| !v.is_none()) {
            self.spawn_actions(list)?
        } else {
            vec![]
        };
        let attributes = self.spawn_attributes(kw)?;
        self.audit("os.posix_spawn", args)?;
        self.validate_actions(&actions)?;
        let args_ptr = pointers(&argv);
        let env_ptr = pointers(&environ);
        let pid = checked::spawn(
            &path,
            name == "posix_spawnp",
            &actions,
            &attributes,
            &args_ptr,
            &env_ptr,
        )
        .map_err(|e| filename_error(e, &filename))?;
        self.children.insert(pid);
        Ok(V::int(pid.into()))
    }
}
