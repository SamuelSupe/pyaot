//! File mode predicates use the target mode_t. The BSD flags are portable
//! stat module constants and are not Linux chmod bits.
use super::*;

pub fn init(attrs: &V) {
    export(
        attrs,
        "_stat",
        "S_IMODE S_IFMT filemode S_ISDIR S_ISCHR S_ISBLK S_ISREG S_ISFIFO S_ISLNK S_ISSOCK S_ISDOOR S_ISPORT S_ISWHT",
    );
    macro_rules! modes {($($key:ident),*)=>{$(attrs.put(stringify!($key),V::int(libc::$key.into()));)*}}
    modes!(
        S_IFDIR, S_IFCHR, S_IFBLK, S_IFREG, S_IFIFO, S_IFLNK, S_IFSOCK, S_ISUID, S_ISGID, S_ISVTX,
        S_IRWXU, S_IRUSR, S_IWUSR, S_IXUSR, S_IRWXG, S_IRGRP, S_IWGRP, S_IXGRP, S_IRWXO, S_IROTH,
        S_IWOTH, S_IXOTH
    );
    for (i, name) in
        "ST_MODE ST_INO ST_DEV ST_NLINK ST_UID ST_GID ST_SIZE ST_ATIME ST_MTIME ST_CTIME"
            .split_whitespace()
            .enumerate()
    {
        attrs.put(name, V::int(i as i64));
    }
    for (name, bits) in [
        ("S_ENFMT", libc::S_ISGID),
        ("S_IREAD", libc::S_IRUSR),
        ("S_IWRITE", libc::S_IWUSR),
        ("S_IEXEC", libc::S_IXUSR),
        ("S_IFDOOR", 0),
        ("S_IFPORT", 0),
        ("S_IFWHT", 0),
        ("UF_SETTABLE", 0xffff),
        ("UF_NODUMP", 1),
        ("UF_IMMUTABLE", 2),
        ("UF_APPEND", 4),
        ("UF_OPAQUE", 8),
        ("UF_NOUNLINK", 16),
        ("UF_COMPRESSED", 32),
        ("UF_TRACKED", 64),
        ("UF_DATAVAULT", 128),
        ("UF_HIDDEN", 0x8000),
        ("SF_SETTABLE", 0xffff0000),
        ("SF_ARCHIVED", 0x10000),
        ("SF_IMMUTABLE", 0x20000),
        ("SF_APPEND", 0x40000),
        ("SF_NOUNLINK", 0x100000),
        ("SF_SNAPSHOT", 0x200000),
        ("SF_FIRMLINK", 0x800000),
        ("SF_DATALESS", 0x40000000),
    ] {
        attrs.put(name, V::int(bits.into()));
    }
}

fn filemode(mode: libc::mode_t) -> String {
    let mut out = String::with_capacity(10);
    out.push(match mode & libc::S_IFMT {
        libc::S_IFDIR => 'd',
        libc::S_IFREG => '-',
        libc::S_IFIFO => 'p',
        libc::S_IFLNK => 'l',
        libc::S_IFCHR => 'c',
        libc::S_IFBLK => 'b',
        libc::S_IFSOCK => 's',
        _ => '?',
    });
    for (shift, special, on, off) in [
        (6, libc::S_ISUID, 's', 'S'),
        (3, libc::S_ISGID, 's', 'S'),
        (0, libc::S_ISVTX, 't', 'T'),
    ] {
        let group = mode >> shift;
        out.push(if group & 4 != 0 { 'r' } else { '-' });
        out.push(if group & 2 != 0 { 'w' } else { '-' });
        out.push(match (group & 1 != 0, mode & special != 0) {
            (true, true) => on,
            (false, true) => off,
            (true, false) => 'x',
            (false, false) => '-',
        });
    }
    out
}

pub fn call(vm: &mut Vm, name: &str, args: &[V], kw: &Kw) -> Py {
    no_kw(name, kw)?;
    arity(name, args, 1, 1)?;
    let value = vm.index_integer(&args[0])?;
    if value.is_negative() {
        return Err(overflow("can't convert negative value to unsigned int"));
    }
    let raw = value
        .to_u64()
        .ok_or_else(|| overflow("Python int too large to convert to C unsigned long"))?;
    let mode = libc::mode_t::try_from(raw).map_err(|_| overflow("mode out of range"))?;
    let kind = mode & libc::S_IFMT;
    Ok(match name {
        "S_IMODE" => V::int((mode & 0o7777).into()),
        "S_IFMT" => V::int(kind.into()),
        "filemode" => V::str(filemode(mode)),
        "S_ISDIR" => V::bool(kind == libc::S_IFDIR),
        "S_ISCHR" => V::bool(kind == libc::S_IFCHR),
        "S_ISBLK" => V::bool(kind == libc::S_IFBLK),
        "S_ISREG" => V::bool(kind == libc::S_IFREG),
        "S_ISFIFO" => V::bool(kind == libc::S_IFIFO),
        "S_ISLNK" => V::bool(kind == libc::S_IFLNK),
        "S_ISSOCK" => V::bool(kind == libc::S_IFSOCK),
        "S_ISDOOR" | "S_ISPORT" | "S_ISWHT" => V::bool(false),
        _ => return Err(err("AttributeError", name)),
    })
}
