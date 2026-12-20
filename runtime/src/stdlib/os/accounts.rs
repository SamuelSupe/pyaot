//! Linux name service lookups. Each query owns its storage, including the
//! pointer array returned by getgr*_r. Enumeration has a process-wide cursor.
use super::*;
use std::{
    ffi::{CStr, CString},
    io,
    mem::MaybeUninit,
    ptr,
    sync::Mutex,
};

enum KeyKind {
    Name(CString),
    Id(u32),
    All,
}

struct Enumeration(bool);
impl Drop for Enumeration {
    fn drop(&mut self) {
        // SAFETY: initialized by records, while still holding the cursor lock.
        unsafe {
            if self.0 {
                libc::endgrent()
            } else {
                libc::endpwent()
            }
        }
    }
}

fn records<T>(
    group: bool,
    key: &KeyKind,
    read: impl Fn(*mut T, *mut libc::c_char, usize, *mut *mut T) -> i32,
    convert: unsafe fn(&T) -> V,
) -> Py {
    static LOCK: Mutex<()> = Mutex::new(());
    let all = matches!(key, KeyKind::All);
    let _guard = all.then(|| LOCK.lock().unwrap_or_else(|e| e.into_inner()));
    let _cursor = all.then(|| {
        // SAFETY: only enumeration accesses the cursor and holds LOCK.
        unsafe {
            if group {
                libc::setgrent()
            } else {
                libc::setpwent()
            }
        }
        Enumeration(group)
    });
    let mut rows = Vec::new();
    let mut buffer = vec![0u8; 4096];
    loop {
        let mut row = MaybeUninit::<T>::uninit();
        let mut out = ptr::null_mut();
        let rc = read(
            row.as_mut_ptr(),
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            &mut out,
        );
        if rc == libc::ERANGE {
            let old = buffer.len();
            buffer
                .try_reserve_exact(old)
                .map_err(|_| err("MemoryError", ""))?;
            buffer.resize(old * 2, 0);
            continue;
        }
        if rc == libc::ENOENT || rc == libc::ESRCH || (rc == 0 && out.is_null()) {
            return Ok(if all { V::list(rows) } else { V::NONE });
        }
        if rc != 0 {
            return Err(os_error(io::Error::from_raw_os_error(rc)));
        }
        // SAFETY: successful reentrant libc lookups initialize the record
        // and point its strings into buffer. Copy them before the next read.
        let item = unsafe { convert(row.assume_init_ref()) };
        if !all {
            return Ok(item);
        }
        rows.push(item)
    }
}

unsafe fn field(p: *const libc::c_char) -> V {
    if p.is_null() {
        return V::NONE;
    }
    // SAFETY: the owning libc record and its string buffer are still alive.
    V::str(codec::os_decode(unsafe { CStr::from_ptr(p) }.to_bytes()))
}

unsafe fn user(row: &libc::passwd) -> V {
    // SAFETY: getpw*_r initializes all fields on a successful lookup.
    unsafe {
        V::tuple(vec![
            field(row.pw_name),
            field(row.pw_passwd),
            V::int(row.pw_uid.into()),
            V::int(row.pw_gid.into()),
            field(row.pw_gecos),
            field(row.pw_dir),
            field(row.pw_shell),
        ])
    }
}

unsafe fn group(row: &libc::group) -> V {
    let mut names = Vec::new();
    let mut p = row.gr_mem;
    // SAFETY: gr_mem is a null-terminated array of C string pointers.
    unsafe {
        while !p.is_null() && !(*p).is_null() {
            names.push(field(*p));
            p = p.add(1);
        }
        V::tuple(vec![
            field(row.gr_name),
            field(row.gr_passwd),
            V::int(row.gr_gid.into()),
            V::list(names),
        ])
    }
}

pub(super) fn lookup(groups: bool, args: &[V], kw: &Kw) -> Py {
    no_kw("account", kw)?;
    arity("account", args, 1, 1)?;
    let value = &args[0];
    let key = if value.is_none() {
        KeyKind::All
    } else if value.is_int() {
        KeyKind::Id(u32::try_from(value.as_i64()?).map_err(|_| overflow("invalid id"))?)
    } else {
        let name = methods::binary::bytes_data(value)?;
        KeyKind::Name(CString::new(name).map_err(|_| value_error("embedded null byte"))?)
    };
    // SAFETY: records provides a writable row, scratch space and result
    // pointer. Any query name is NUL-terminated and owned by key.
    if groups {
        records(
            true,
            &key,
            |p, b, n, r| unsafe {
                match &key {
                    KeyKind::Name(name) => libc::getgrnam_r(name.as_ptr(), p, b, n, r),
                    KeyKind::Id(id) => libc::getgrgid_r(*id, p, b, n, r),
                    KeyKind::All => libc::getgrent_r(p, b, n, r),
                }
            },
            group,
        )
    } else {
        records(
            false,
            &key,
            |p, b, n, r| unsafe {
                match &key {
                    KeyKind::Name(name) => libc::getpwnam_r(name.as_ptr(), p, b, n, r),
                    KeyKind::Id(id) => libc::getpwuid_r(*id, p, b, n, r),
                    KeyKind::All => libc::getpwent_r(p, b, n, r),
                }
            },
            user,
        )
    }
}
