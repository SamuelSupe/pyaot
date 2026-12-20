//! Locate the compiler itself for runtime discovery, output protection and
//! manifest hashing. When the Linux loader is invoked explicitly, /proc/self/exe
//! names the loader and even argv[0] can have been overridden with --argv0.
use anyhow::{Context, Result, ensure};
use std::{
    env,
    ffi::OsStr,
    fs,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

fn mapped_image(maps: &[u8], pc: usize) -> Option<&Path> {
    maps.split(|&b| b == b'\n').find_map(|row| {
        let mut fields = row.splitn(6, |&b| b == b' ');
        let (a, b) = std::str::from_utf8(fields.next()?).ok()?.split_once('-')?;
        let range = usize::from_str_radix(a, 16).ok()?..usize::from_str_radix(b, 16).ok()?;
        if !range.contains(&pc) || !fields.next()?.contains(&b'x') {
            return None;
        }
        let file = fields.nth(3)?.trim_ascii_start();
        let path = Path::new(OsStr::from_bytes(file));
        path.is_absolute().then_some(path)
    })
}

pub(super) fn path() -> Result<PathBuf> {
    let exe = env::current_exe()?;
    if !exe
        .file_name()
        .is_some_and(|s| s.as_encoded_bytes().starts_with(b"ld-linux-"))
    {
        return Ok(exe);
    }
    let mapping = fs::read("/proc/self/maps").context("locating compiler loaded by ld-linux")?;
    let file = mapped_image(&mapping, path as *const () as usize)
        .context("cannot identify compiler mapping")?;
    ensure!(file.is_file(), "compiler image is no longer available");
    Ok(file.to_path_buf())
}

pub(super) fn open(bin: &Path) -> Result<fs::File> {
    // Keep the kernel's stable reference during an ordinary in-place upgrade.
    if env::current_exe()?.as_path() == bin
        && let Ok(file) = fs::File::open("/proc/self/exe")
    {
        return Ok(file);
    }
    Ok(fs::File::open(bin)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loader_mapping_with_spaces() {
        let maps=b"0100-0200 r--p 0 00:23 590   /bin/ld-linux-x86-64.so.2\n0200-0300 r-xp 2 00:23 123    /opt/two words/pyaot\n0300-0400 r-xp 0 00:00 0   [vdso]\n";
        assert_eq!(
            mapped_image(maps, 0x200),
            Some(Path::new("/opt/two words/pyaot"))
        );
        assert_eq!(mapped_image(maps, 0x1ff), None);
        assert_eq!(mapped_image(maps, 0x300), None);
    }
}
