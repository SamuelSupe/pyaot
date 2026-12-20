//! Linux extended stat records. Only fields marked valid in the returned
//! mask are exposed. A timestamp includes its separate integer nanoseconds.
use super::*;
use descriptors::{c_path, filename_error};
use std::io;

pub(super) const NAMES: &str = "statx major minor makedev";

const MASKS: &[(&str, u32)] = &[
    ("STATX_TYPE", 1),
    ("STATX_MODE", 2),
    ("STATX_NLINK", 4),
    ("STATX_UID", 8),
    ("STATX_GID", 16),
    ("STATX_ATIME", 32),
    ("STATX_MTIME", 64),
    ("STATX_CTIME", 128),
    ("STATX_INO", 0x100),
    ("STATX_SIZE", 0x200),
    ("STATX_BLOCKS", 0x400),
    ("STATX_BASIC_STATS", 0x7ff),
    ("STATX_BTIME", 0x800),
    ("STATX_MNT_ID", 0x1000),
    ("STATX_DIOALIGN", 0x2000),
    ("STATX_MNT_ID_UNIQUE", 0x4000),
    ("STATX_SUBVOL", 0x8000),
    ("STATX_WRITE_ATOMIC", 0x10000),
    ("STATX_DIO_READ_ALIGN", 0x20000),
];

pub(super) fn init(attrs: &V) {
    export(attrs, "os", NAMES);
    for &(name, number) in MASKS {
        attrs.put(name, V::int(number.into()))
    }
    for (name, number) in [
        ("NODEV", -1),
        ("AT_NO_AUTOMOUNT", 0x800),
        ("AT_STATX_SYNC_AS_STAT", 0),
        ("AT_STATX_FORCE_SYNC", 0x2000),
        ("AT_STATX_DONT_SYNC", 0x4000),
    ] {
        attrs.put(name, V::int(number))
    }
}

fn dev_number(vm: &mut Vm, value: &V) -> Py<u32> {
    let v = vm.index(value)?;
    if v == -1 {
        return Ok(u32::MAX);
    }
    u32::try_from(v).map_err(|_| overflow("device number out of range"))
}

fn device_value(dev: u64) -> V {
    if dev == u64::MAX {
        V::int(-1)
    } else {
        V::big(dev.into())
    }
}

// The libc crate currently exposes the original statx prefix, ending at
// stx_dio_offset_align. Linux allocates the following fields from reserved
// space. Keep the kernel's fixed-size, naturally aligned output buffer intact.
#[repr(C, align(8))]
struct StatBuffer([u8; 256]);
const _: () = assert!(size_of::<libc::statx>() == 256 && align_of::<libc::statx>() <= 8);
const _: () = assert!(std::mem::offset_of!(libc::statx, stx_dio_offset_align) == 156);

impl StatBuffer {
    fn field(&self, at: usize) -> u32 {
        u32::from_ne_bytes(self.0[at..at + 4].try_into().unwrap())
    }
    fn populate(&self, attrs: &V) {
        // SAFETY: all bytes are initialized, the integer-only statx layout
        // has the expected offset, alignment and exact buffer size above.
        let s = unsafe { &*self.0.as_ptr().cast::<libc::statx>() };
        let put = |name: &str, mask: u32, value: V| {
            attrs.put(
                name,
                if s.stx_mask & mask == mask {
                    value
                } else {
                    V::NONE
                },
            )
        };
        macro_rules! field {
            ($key:ident,$mask:expr) => {
                put(stringify!($key), $mask, V::big(s.$key.into()))
            };
        }
        field!(stx_mask, 0);
        field!(stx_blksize, 0);
        field!(stx_attributes, 0);
        field!(stx_attributes_mask, 0);
        field!(stx_rdev_major, 0);
        field!(stx_rdev_minor, 0);
        put(
            "stx_rdev",
            0,
            device_value(libc::makedev(s.stx_rdev_major, s.stx_rdev_minor)),
        );
        field!(stx_dev_major, 0);
        field!(stx_dev_minor, 0);
        put(
            "stx_dev",
            0,
            device_value(libc::makedev(s.stx_dev_major, s.stx_dev_minor)),
        );
        field!(stx_mode, 3);
        field!(stx_nlink, 4);
        field!(stx_uid, 8);
        field!(stx_gid, 16);
        field!(stx_ino, 0x100);
        field!(stx_size, 0x200);
        field!(stx_blocks, 0x400);
        for (name, mask, t) in [
            ("stx_atime", 32, &s.stx_atime),
            ("stx_btime", 0x800, &s.stx_btime),
            ("stx_ctime", 128, &s.stx_ctime),
            ("stx_mtime", 64, &s.stx_mtime),
        ] {
            put(
                name,
                mask,
                V::float(t.tv_sec as f64 + t.tv_nsec as f64 / 1e9),
            );
            put(
                &format!("{name}_ns"),
                mask,
                V::big(BigInt::from(t.tv_sec) * 1_000_000_000 + t.tv_nsec),
            );
        }
        field!(stx_mnt_id, 0x1000);
        field!(stx_dio_mem_align, 0x2000);
        field!(stx_dio_offset_align, 0x2000);
        put(
            "stx_subvol",
            0x8000,
            V::big(u64::from_ne_bytes(self.0[160..168].try_into().unwrap()).into()),
        );
        for (name, offset) in [
            ("stx_atomic_write_unit_min", 168),
            ("stx_atomic_write_unit_max", 172),
            ("stx_atomic_write_segments_max", 176),
            ("stx_atomic_write_unit_max_opt", 184),
        ] {
            put(name, 0x10000, V::int(self.field(offset).into()))
        }
        put(
            "stx_dio_read_offset_align",
            0x20000,
            V::int(self.field(180).into()),
        );
    }
}

impl Vm {
    pub(super) fn extended_stat(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        if n != "statx" {
            no_kw(n, kw)?;
            if n == "makedev" {
                arity(n, args, 2, 2)?;
                let major = dev_number(self, &args[0])?;
                let minor = dev_number(self, &args[1])?;
                return Ok(device_value(libc::makedev(major, minor)));
            }
            arity(n, args, 1, 1)?;
            let value = self.index_integer(&args[0])?;
            let dev = if value == BigInt::from(-1) {
                u64::MAX
            } else {
                value
                    .to_u64()
                    .ok_or_else(|| overflow("device out of range"))?
            };
            let part = if n == "major" {
                libc::major(dev)
            } else {
                libc::minor(dev)
            };
            return Ok(V::int(if part == u32::MAX { -1 } else { part.into() }));
        }
        arity(n, args, 0, 2)?;
        let [input, mask, flags, dir, follow] = named(
            n,
            args,
            kw,
            ["path", "mask", "flags", "dir_fd", "follow_symlinks"],
            2,
        )?;
        let input = input.unwrap();
        let mask = self.index(mask.unwrap())? as u32 & MASKS.iter().fold(0, |m, (_, bit)| m | bit);
        let mut flags = i32::try_from(flags.map(|f| self.index(f)).transpose()?.unwrap_or(0))
            .map_err(|_| overflow("flags out of range"))?;
        let follow = follow.map(|v| self.truth(v)).transpose()?.unwrap_or(true);
        if flags & (libc::AT_SYMLINK_NOFOLLOW | libc::AT_SYMLINK_FOLLOW) != 0 {
            return Err(value_error(
                "use follow_symlinks instead of AT_SYMLINK flags",
            ));
        }
        if flags & libc::AT_EMPTY_PATH != 0 {
            return Err(value_error("use dir_fd instead of AT_EMPTY_PATH"));
        }
        if !follow {
            flags |= libc::AT_SYMLINK_NOFOLLOW
        }
        let (base, name, path) = if input.storage().is_int() {
            if dir.is_some_and(|v| !v.is_none()) || !follow {
                return Err(value_error("cannot use fd with dir_fd or follow_symlinks"));
            }
            flags |= libc::AT_EMPTY_PATH;
            (self.dir_fd(Some(input))?, None, PathBuf::new())
        } else {
            let (name, path) = self.native_path_argument(input, true)?;
            (self.dir_fd(dir)?, Some(name), path)
        };
        let c = c_path(&path)?;
        let mut data = StatBuffer([0; 256]);
        // SAFETY: c is NUL-terminated and the output buffer has the layout
        // checked above. No flags outside the known output mask are requested.
        if unsafe { libc::statx(base, c.as_ptr(), flags, mask, data.0.as_mut_ptr().cast()) } < 0 {
            let e = io::Error::last_os_error();
            return Err(if let Some(v) = name {
                filename_error(e, &v)
            } else {
                os_error(e)
            });
        }
        let cls = self.os_record_class("statx_result")?;
        let value = self.allocate_instance(&cls)?;
        data.populate(&value.attrs().unwrap());
        Ok(value)
    }
}
