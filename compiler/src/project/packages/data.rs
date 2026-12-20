//! Collect explicitly requested data from a directory on the import path.
//! Never traverse links or ask the Python package which files to include.
use super::super::*;
use std::{collections::BTreeMap, io::Read};

#[derive(Default)]
pub(super) struct Collector {
    files: BTreeMap<PathBuf, Vec<u8>>,
    sources: BTreeMap<PathBuf, PathBuf>,
    entries: usize,
    size: u64,
}

impl Collector {
    pub(super) fn generated(&mut self, files: BTreeMap<PathBuf, Vec<u8>>) -> Result<()> {
        for (name, contents) in files {
            self.size += contents.len() as u64;
            ensure!(
                self.size <= archive::MAX_EXPANDED,
                "[E205] package data size limit exceeded"
            );
            ensure!(
                !self.files.contains_key(&name),
                "[E205] duplicate package data: {}",
                name.display()
            );
            self.files.insert(name, contents);
        }
        Ok(())
    }

    fn read(&mut self, root: &Path, relative: &Path) -> Result<()> {
        let path = root.join(relative);
        if let Some(previous) = self.sources.get(relative) {
            ensure!(
                previous == &path,
                "[E205] duplicate package data: {}",
                relative.display()
            );
            return Ok(());
        }
        let meta = path.symlink_metadata()?;
        ensure!(
            meta.is_file(),
            "[E205] expected regular file: {}",
            path.display()
        );
        let limit = archive::MAX_MEMBER.min(archive::MAX_EXPANDED - self.size);
        ensure!(
            meta.len() <= limit,
            "[E205] package data size limit exceeded: {}",
            path.display()
        );
        let mut data = Vec::new();
        fs::File::open(&path)?
            .take(limit + 1)
            .read_to_end(&mut data)?;
        ensure!(
            data.len() as u64 <= limit,
            "[E205] package data size limit exceeded: {}",
            path.display()
        );
        self.size += data.len() as u64;
        self.sources.insert(relative.to_owned(), path);
        ensure!(
            self.files.insert(relative.to_owned(), data).is_none(),
            "[E205] duplicate package data: {}",
            relative.display()
        );
        Ok(())
    }

    fn directory(&mut self, root: &Path, relative: &Path, metadata: bool) -> Result<()> {
        let mut todo = vec![relative.to_owned()];
        while let Some(dir) = todo.pop() {
            let path = root.join(&dir);
            ensure!(
                path.symlink_metadata()?.is_dir(),
                "[E205] expected directory without symlinks: {}",
                path.display()
            );
            for item in fs::read_dir(&path)? {
                let item = item?;
                self.entries += 1;
                ensure!(
                    self.entries <= archive::MAX_ENTRIES,
                    "[E205] too many package data entries"
                );
                let filename = item.file_name();
                let name = filename
                    .to_str()
                    .context("[E205] package data path is not UTF-8")?;
                if metadata
                    && dir == relative
                    && !matches!(
                        name,
                        "METADATA"
                            | "WHEEL"
                            | "RECORD"
                            | "entry_points.txt"
                            | "top_level.txt"
                            | "licenses"
                            | "LICENSE"
                            | "LICENSE.txt"
                            | "LICENSE.md"
                    )
                {
                    continue;
                }
                let child = dir.join(name);
                if !archive::is_package_data(&child) {
                    continue;
                }
                let kind = item.file_type()?;
                if kind.is_dir() {
                    if metadata && dir == relative && name != "licenses" {
                        bail!("[E206] expected metadata file: {}", child.display());
                    }
                    todo.push(child);
                } else {
                    self.read(root, &child)?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn metadata(&mut self, root: &Path, dir: &Path) -> Result<wheel::Distribution> {
        self.directory(root, dir, true)?;
        wheel::Distribution::read(dir.to_owned(), &self.files)
    }

    pub(super) fn entry_points(&self, dist: &wheel::Distribution) -> Option<&[u8]> {
        self.files.get(&dist.entry_path()).map(Vec::as_slice)
    }

    pub(super) fn package(&mut self, resolver: &Resolver, name: &str) -> Result<()> {
        let origin = &resolver.origins[name];
        ensure!(
            origin.package() && !origin.roots().is_empty(),
            "[E205] --collect-data requires a source package: {name}"
        );
        let relative = PathBuf::from(name.replace('.', "/"));
        for i in origin.roots() {
            if resolver.archives.contains_key(&i) {
                // Archive::collect includes the same package automatically.
                continue;
            }
            let root = &resolver.paths[i];
            let mut prefix = root.clone();
            for part in relative.iter() {
                prefix.push(part);
                ensure!(
                    !prefix.is_symlink(),
                    "[E205] package data path contains symlink: {}",
                    prefix.display()
                );
            }
            self.directory(root, &relative, false)?;
        }
        Ok(())
    }

    pub(super) fn finish(self, project: &mut Project) {
        project.protected.extend(self.sources.into_values());
        for (name, bytes) in self.files {
            project
                .archives
                .assets
                .insert(name.to_string_lossy().into_owned(), bytes);
        }
    }
}
