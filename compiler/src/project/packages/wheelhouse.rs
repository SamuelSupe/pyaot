//! Search explicit local directories. Only chosen archives enter the import graph.
use super::{DependencyCheck, Selected, archive::Archive, wheel};
use anyhow::{Context, Result, bail, ensure};
use pep508_rs::pep440_rs::Version;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};

// Bound speculative work for conflicting graphs. The depth-first stack holds
// only the current branch's archives; rejected versions are dropped on pop.
const MAX_ATTEMPTS: usize = 4096;

#[derive(Debug)]
struct Candidate {
    name: String,
    version: Version,
    python: String,
    build: Option<(u64, String)>,
    priority: usize,
    path: PathBuf,
}

fn supports_python(tag: &str) -> bool {
    let Some(minor) = tag.strip_prefix("py3") else {
        return false;
    };
    minor.is_empty()
        || minor.parse::<u32>().is_ok_and(|n| {
            minor == n.to_string()
                && n <= crate::LANGUAGE_TARGET
                    .strip_prefix("3.")
                    .unwrap()
                    .parse()
                    .unwrap()
        })
}

impl Candidate {
    fn parse(path: PathBuf, priority: usize) -> Option<Self> {
        let parts = path
            .file_name()?
            .to_str()?
            .strip_suffix(".whl")?
            .split('-')
            .collect::<Vec<_>>();
        let (name, version, build, python) = match parts.as_slice() {
            [name, version, python, "none", "any"] => (*name, *version, None, *python),
            [name, version, build, python, "none", "any"] => {
                let digits = build.bytes().take_while(u8::is_ascii_digit).count();
                let (number, suffix) = build.split_at(digits);
                (
                    *name,
                    *version,
                    Some((number.parse().ok()?, suffix.to_owned())),
                    *python,
                )
            }
            _ => return None,
        };
        if !wheel::valid_name(name) || !python.split('.').any(supports_python) {
            return None;
        }
        Some(Self {
            name: wheel::normalize(name),
            version: version.parse().ok()?,
            python: python.to_owned(),
            build,
            priority,
            path,
        })
    }

    fn load(&self, root: usize) -> Result<Archive> {
        ensure!(
            self.path.symlink_metadata()?.is_file(),
            "[E216] expected a regular wheel file: {}",
            self.path.display()
        );
        let archive = Archive::open(&self.path, root)?;
        let metadata = archive
            .distribution
            .as_ref()
            .context("[E206] missing wheel metadata")?;
        ensure!(
            metadata.canonical_name() == self.name
                && metadata.version.parse::<Version>().as_ref().ok() == Some(&self.version),
            "[E216] wheel filename disagrees with METADATA: {}",
            self.path.display()
        );
        let wheel = std::str::from_utf8(
            archive
                .file(&metadata.wheel_path())
                .context("[E206] missing WHEEL")?,
        )?;
        ensure!(
            wheel
                .lines()
                .take_while(|line| !line.is_empty())
                .any(|line| {
                    let Some((key, value)) = line.split_once(':') else {
                        return false;
                    };
                    key.eq_ignore_ascii_case("Tag")
                        && value.trim().strip_suffix("-none-any").is_some_and(|tag| {
                            supports_python(tag) && self.python.split('.').any(|py| py == tag)
                        })
                }),
            "[E216] wheel filename has no compatible Tag in WHEEL: {}",
            self.path.display()
        );
        Ok(archive)
    }
}

fn index(dirs: &[PathBuf]) -> Result<BTreeMap<String, Vec<Candidate>>> {
    let mut known = BTreeSet::new();
    let mut packages = BTreeMap::<String, Vec<Candidate>>::new();
    for (priority, source) in dirs.iter().enumerate() {
        let context = || format!("[E216] reading wheelhouse {}", source.display());
        let dir = source.canonicalize().with_context(context)?;
        if !known.insert(dir.clone()) {
            continue;
        }
        for file in fs::read_dir(dir).with_context(context)? {
            let file = file.with_context(context)?;
            if file.file_type()?.is_file()
                && let Some(candidate) = Candidate::parse(file.path(), priority)
            {
                packages
                    .entry(candidate.name.clone())
                    .or_default()
                    .push(candidate);
            }
        }
    }
    for candidates in packages.values_mut() {
        // Filesystem enumeration order must never affect this choice.
        candidates.sort_by(|a, b| {
            b.version
                .is_stable()
                .cmp(&a.version.is_stable())
                .then_with(|| b.version.cmp(&a.version))
                .then_with(|| b.build.cmp(&a.build))
                .then_with(|| a.priority.cmp(&b.priority))
                .then_with(|| a.path.file_name().cmp(&b.path.file_name()))
        });
    }
    Ok(packages)
}

pub(super) struct Selection {
    pub archives: Vec<(PathBuf, Archive)>,
    pub check: DependencyCheck,
}

pub(super) fn select(
    dirs: &[PathBuf],
    root: usize,
    fixed: &[Selected],
    assess: impl Fn(&[Selected]) -> Result<DependencyCheck>,
) -> Result<Selection> {
    let pool = index(dirs)?;
    let mut selected = fixed.to_vec();
    let mut loaded = Vec::new();
    let mut choices = Vec::new();
    let mut attempts = 0;
    let mut failure = None;
    loop {
        // Re-evaluate extras and markers for this branch. No requirement from
        // a discarded version may constrain the next version.
        let report = assess(&selected)?;
        if report.errors.is_empty() {
            return Ok(Selection {
                archives: loaded,
                check: report,
            });
        }
        if let Some(name) = report.missing() {
            let compatible = pool
                .get(name)
                .into_iter()
                .flatten()
                .filter(|c| report.accepts(name, &c.version))
                .collect::<Vec<_>>();
            choices.push(compatible.into_iter());
        }
        if failure
            .as_ref()
            .is_none_or(|(depth, _)| loaded.len() > *depth)
        {
            failure = Some((loaded.len(), report));
        }
        loop {
            if choices.is_empty() {
                let (_, mut report) = failure.unwrap();
                report.errors.push(format!(
                    "[E213] no compatible selection in the supplied wheelhouse directories ({attempts} candidates tried)"
                ));
                return Err(report.into());
            }
            if choices.len() == loaded.len() {
                loaded.pop();
                selected.pop();
            }
            if let Some(file) = choices.last_mut().unwrap().next() {
                attempts += 1;
                if attempts > MAX_ATTEMPTS {
                    bail!(
                        "[E216] wheelhouse search exceeded {MAX_ATTEMPTS} attempts; narrow --require or pin a wheel with --root"
                    );
                }
                let index = root + loaded.len();
                let archive = file.load(index)?;
                selected.push(Selected {
                    root: index,
                    kind: "wheel",
                    metadata: archive.distribution.as_ref().unwrap().clone(),
                });
                loaded.push((file.path.clone(), archive));
                break;
            }
            choices.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_wheels_only() {
        let parse = |s: &str| Candidate::parse(s.into(), 0);
        let wheel = parse("hello_world-2.1-12abc-py2.py3-none-any.whl").unwrap();
        assert_eq!(wheel.name, "hello-world");
        assert_eq!(wheel.build.unwrap(), (12, "abc".into()));
        assert!(parse("a-1-py315-none-any.whl").is_some());
        assert!(parse("a-1-py310-none-any.whl").is_some());
        for bad in [
            "a-1-py2-none-any.whl",
            "a-1-py316-none-any.whl",
            "a-1-cp315-abi3-any.whl",
            "a-1-py3-none-linux_x86_64.whl",
            "a-1-bad-py3-none-any.whl",
            "a-1-py3foo-none-any.whl",
        ] {
            assert!(parse(bad).is_none(), "{bad}");
        }
    }
}
