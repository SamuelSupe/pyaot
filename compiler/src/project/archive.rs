//! Indexed package sources. Never extract an input archive, run an installer,
//! or make source text available to the application as a data resource.
use super::*;
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use zip::ZipArchive;

const MIB: u64 = 1 << 20;
const MAX_INPUT: u64 = 128 * MIB;
pub(super) const MAX_EXPANDED: u64 = 256 * MIB;
pub(super) const MAX_MEMBER: u64 = 64 * MIB;
pub(super) const MAX_ENTRIES: usize = 65_536;

pub(super) struct Archive {
    files: BTreeMap<PathBuf, Vec<u8>>,
    dirs: BTreeSet<PathBuf>,
    identity: serde_json::Value,
    pub distribution: Option<wheel::Distribution>,
}

#[derive(Default)]
pub struct ArchiveInputs {
    pub reports: Vec<serde_json::Value>,
    pub assets: BTreeMap<String, Vec<u8>>,
}

pub(super) fn is_package_data(path: &Path) -> bool {
    !path
        .iter()
        .any(|part| part == "__pycache__" || part.as_encoded_bytes().starts_with(b"."))
        && !matches!(
            path.extension().and_then(|e| e.to_str()),
            Some(
                "py" | "pyi"
                    | "pyc"
                    | "pyo"
                    | "pyw"
                    | "pth"
                    | "pyd"
                    | "so"
                    | "dll"
                    | "dylib"
                    | "exe"
            )
        )
}

// ZipArchive indexes by name, so duplicate entries would otherwise silently
// replace earlier ones. Check all record boundaries against the original
// directory before using the index.
fn check_directory(bytes: &[u8], start: u64, expected: usize) -> Result<()> {
    let mut pos = usize::try_from(start)?;
    let mut count = 0;
    while bytes.get(pos..pos + 4) == Some(b"PK\x01\x02") {
        let header = bytes
            .get(pos..pos + 46)
            .context("truncated central directory")?;
        pos += 46;
        for i in [28, 30, 32] {
            pos += u16::from_le_bytes([header[i], header[i + 1]]) as usize;
        }
        ensure!(pos <= bytes.len(), "truncated central directory record");
        count += 1;
        ensure!(count <= MAX_ENTRIES, "too many archive members");
    }
    ensure!(
        count == expected,
        "duplicate or inconsistent archive members"
    );
    Ok(())
}

fn normalized(raw: &str, dir: bool) -> Result<&Path> {
    let name = if dir {
        raw.strip_suffix('/').unwrap_or(raw)
    } else {
        raw
    };
    ensure!(
        !name.is_empty()
            && !name.contains(['\\', '\0'])
            && !name.split('/').any(|s| matches!(s, "" | "." | ".."))
            && !name.split('/').next().unwrap_or("").contains(':'),
        "invalid archive member {raw:?}"
    );
    Ok(Path::new(name))
}

fn installed_path(path: &Path, wheel: bool) -> Option<&Path> {
    if !wheel {
        return Some(path);
    }
    let mut parts = path.components();
    let first = parts.next()?.as_os_str().to_str()?;
    if !first.ends_with(".data") {
        return Some(path);
    }
    if parts.next()?.as_os_str() != "purelib" {
        return None;
    }
    let rel = parts.as_path();
    (!rel.as_os_str().is_empty()).then_some(rel)
}

impl Archive {
    pub fn open(path: &Path, root: usize) -> Result<Self> {
        let wheel = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("whl"));
        ensure!(
            wheel
                || path.extension().is_some_and(
                    |ext| ext.eq_ignore_ascii_case("zip") || ext.eq_ignore_ascii_case("pyz")
                ),
            "[E200] expected a source directory, .whl, .zip or .pyz: {}",
            path.display()
        );
        let mut bytes = Vec::new();
        fs::File::open(path)?
            .take(MAX_INPUT + 1)
            .read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= MAX_INPUT,
            "[E206] archive exceeds 128 MiB"
        );
        let mut zip = ZipArchive::new(Cursor::new(&bytes))
            .with_context(|| format!("[E206] invalid archive {}", path.display()))?;
        check_directory(&bytes, zip.central_directory_start(), zip.len())
            .context("[E206] invalid ZIP directory")?;
        let mut ranges = BTreeMap::new();
        let directory = zip.central_directory_start();
        let mut files = BTreeMap::new();
        let mut dirs = BTreeSet::new();
        let mut remaining = MAX_EXPANDED;
        let mut wheel_info = None;
        for index in 0..zip.len() {
            let file = zip
                .by_index(index)
                .with_context(|| format!("[E206] cannot open archive member {index}"))?;
            let start = file.data_start();
            let end = start
                .checked_add(file.compressed_size())
                .context("[E206] invalid ZIP offset")?;
            ensure!(
                end <= directory,
                "[E206] ZIP member overlaps the central directory"
            );
            if end > start {
                ensure!(
                    ranges
                        .range(..end)
                        .next_back()
                        .is_none_or(|(_, previous)| *previous <= start),
                    "[E206] overlapping ZIP members"
                );
                ranges.insert(start, end);
            }
            let raw = file.name().to_owned();
            let member =
                normalized(&raw, file.is_dir()).context("[E206] non-canonical ZIP path")?;
            ensure!(
                !file.is_symlink()
                    && !file.encrypted()
                    && matches!(
                        file.unix_mode().unwrap_or(0) & 0o170000,
                        0 | 0o040000 | 0o100000
                    ),
                "[E206] unexpected archive entry {raw:?}"
            );
            let Some(relative) = installed_path(member, wheel) else {
                continue;
            };
            for parent in relative.ancestors().skip(1) {
                ensure!(
                    !files.contains_key(parent),
                    "[E206] archive file shadows a directory: {}",
                    parent.display()
                );
                dirs.insert(parent.to_owned());
            }
            ensure!(
                !files.contains_key(relative),
                "[E206] duplicate installed path: {}",
                relative.display()
            );
            if file.is_dir() {
                dirs.insert(relative.to_owned());
                continue;
            }
            ensure!(
                !dirs.contains(relative),
                "[E206] directory shadows an archive file: {raw}"
            );
            let size = file.size();
            ensure!(
                size <= MAX_MEMBER && size <= remaining,
                "[E206] archive exceeds expanded size limits at {raw}"
            );
            let mut data = Vec::new();
            file.take(size + 1)
                .read_to_end(&mut data)
                .with_context(|| format!("[E206] cannot decompress {raw}"))?;
            ensure!(
                data.len() as u64 == size,
                "[E206] incorrect member size for {raw}"
            );
            remaining -= size;
            if wheel && raw.ends_with(".dist-info/WHEEL") && raw.matches('/').count() == 1 {
                ensure!(
                    wheel_info
                        .replace(member.parent().unwrap().to_owned())
                        .is_none(),
                    "[E206] wheel must contain one .dist-info/WHEEL"
                );
                let metadata =
                    std::str::from_utf8(&data).context("[E206] invalid WHEEL metadata")?;
                ensure!(
                    metadata.lines().any(|line| line
                        .split_once(':')
                        .is_some_and(|(k, v)| k.eq_ignore_ascii_case("Root-Is-Purelib")
                            && v.trim().eq_ignore_ascii_case("true"))),
                    "[E302] only pure Python wheels are supported: {}",
                    path.display()
                );
            }
            files.insert(relative.to_owned(), data);
        }
        ensure!(
            !wheel || wheel_info.is_some(),
            "[E206] wheel must contain one .dist-info/WHEEL"
        );
        let distribution = wheel_info
            .map(|directory| wheel::Distribution::read(directory, &files))
            .transpose()?;
        let identity = serde_json::json!({"root":root,"name":path.file_name().unwrap_or_default().to_string_lossy(),
            "kind":if wheel{"wheel"}else{"zip"},"members":zip.len(),"sha256":sha(&bytes),"size":bytes.len(),"distribution":distribution});
        Ok(Self {
            files,
            dirs,
            identity,
            distribution,
        })
    }

    pub fn file(&self, path: &Path) -> Option<&[u8]> {
        self.files.get(path).map(Vec::as_slice)
    }
    pub fn is_dir(&self, path: &Path) -> bool {
        self.dirs.contains(path)
    }
    pub fn extension(&self, stem: &Path, part: &str) -> Option<PathBuf> {
        let prefix = stem.with_file_name(format!("{part}."));
        self.files
            .range(prefix.clone()..)
            .map(|(path, _)| path)
            .take_while(|path| {
                path.as_os_str()
                    .as_encoded_bytes()
                    .starts_with(prefix.as_os_str().as_encoded_bytes())
            })
            .find(|path| super::resolver::extension_name(path, part))
            .cloned()
    }

    pub fn collect(self, root: usize, project: &mut Project) -> Result<()> {
        let packages: BTreeSet<_> = project
            .inputs
            .iter()
            .filter(|i| i.package && i.roots.contains(&root))
            .map(|i| i.module.replace('.', "/"))
            .collect();
        for (path, data) in self.files {
            let Some(name) = path.to_str() else { continue };
            let Some((top, _)) = name.split_once('/') else {
                continue;
            };
            if !top.ends_with(".dist-info")
                && !top.ends_with(".egg-info")
                && !packages.contains(top)
            {
                continue;
            }
            if !is_package_data(&path) {
                continue;
            }
            ensure!(
                project
                    .archives
                    .assets
                    .insert(name.to_owned(), data)
                    .is_none(),
                "[E205] duplicate package data: {name}"
            );
        }
        project.archives.reports.push(self.identity);
        Ok(())
    }
}
