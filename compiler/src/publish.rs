//! Stage next to each output so rename stays on one filesystem. A failed
//! installation rolls back the files already published by the same build.
//! A power loss between renames can still be detected via "inspect".
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

// A failed check still writes a report. Compare declared paths even when
// the input is missing, before creating the report's parent directories.
pub(crate) fn path_key(path: &Path) -> Result<PathBuf> {
    use std::path::Component;
    if let Ok(real) = path.canonicalize() {
        return Ok(real);
    }
    let mut key = std::env::current_dir()?;
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                key.pop();
            }
            _ => {
                key.push(part);
                if key.is_symlink()
                    && let Ok(real) = key.canonicalize()
                {
                    key = real;
                }
            }
        }
    }
    Ok(key)
}

pub fn safe_output(path: &Path, protected: &[PathBuf]) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    ensure!(
        !path.is_symlink(),
        "[E501] refusing output symlink {}",
        path.display()
    );
    let p = path_key(path)?;
    ensure!(
        !protected.contains(&p),
        "[E501] refusing to overwrite input {}",
        p.display()
    );
    if path.exists() {
        ensure!(
            path.is_file() && path.metadata()?.nlink() == 1,
            "[E501] expected an unshared output file: {}",
            path.display()
        );
        ensure!(
            path.extension()
                .is_none_or(|x| x != "py" && x != "pyi" && x != "a"),
            "[E501] refusing to overwrite source or archive {}",
            path.display()
        );
    }
    Ok(())
}

struct Staged {
    path: PathBuf,
    staging: TempDir,
    existed: bool,
}

#[derive(Default)]
pub struct Outputs {
    items: Vec<Staged>,
    names: BTreeSet<PathBuf>,
}
impl Outputs {
    pub fn add(&mut self, src: &Path, dest: &Path, protected: &[PathBuf]) -> Result<()> {
        safe_output(dest, protected)?;
        let parent = dest
            .parent()
            .filter(|x| !x.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let path = parent
            .canonicalize()?
            .join(dest.file_name().context("[E501] missing output filename")?);
        ensure!(
            self.names.insert(path.clone()),
            "[E501] overlapping outputs: {}",
            path.display()
        );
        let staging = tempfile::Builder::new()
            .prefix(".pyaot-stage-")
            .tempdir_in(parent)?;
        fs::copy(src, staging.path().join("next"))?;
        let existed = path.exists();
        if existed {
            fs::hard_link(&path, staging.path().join("previous"))?;
        }
        self.items.push(Staged {
            path,
            staging,
            existed,
        });
        Ok(())
    }
    pub fn commit(self) -> Result<()> {
        for (i, item) in self.items.iter().enumerate() {
            if let Err(e) = fs::rename(item.staging.path().join("next"), &item.path) {
                let mut failed = vec![];
                for earlier in self.items[..i].iter().rev() {
                    let restore = if earlier.existed {
                        fs::rename(earlier.staging.path().join("previous"), &earlier.path)
                    } else {
                        fs::remove_file(&earlier.path)
                    };
                    if let Err(err) = restore {
                        failed.push(format!("{}: {err}", earlier.path.display()));
                    }
                }
                if !failed.is_empty() {
                    let recovery = self
                        .items
                        .into_iter()
                        .take(i)
                        .map(|f| f.staging.keep())
                        .collect::<Vec<_>>();
                    bail!(
                        "[E501] installation failed ({e}). Recovery files {recovery:?}. Restore errors: {failed:?}"
                    );
                }
                bail!("[E501] could not install {}: {e}", item.path.display());
            }
        }
        Ok(())
    }
}

pub fn atomic_report(dest: &Path, report: &serde_json::Value) -> Result<()> {
    let dir = dest
        .parent()
        .filter(|x| !x.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(tmp.as_file(), report)?;
    tmp.persist(dest)
        .with_context(|| format!("[E501] cannot publish {}", dest.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failure_preserves_last_success() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let a = dir.path().join("manifest");
        let b = dir.path().join("app");
        let src = dir.path().join("input");
        fs::write(&a, "old")?;
        fs::write(&src, "new")?;
        let mut files = Outputs::default();
        files.add(&src, &a, &[])?;
        files.add(&src, &b, &[])?;
        fs::create_dir(&b)?;
        assert!(files.commit().is_err());
        assert_eq!(fs::read(&a)?, b"old");
        assert!(b.is_dir());
        Ok(())
    }
}
