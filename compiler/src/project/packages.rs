//! Explicit distribution metadata, plugin targets and package data.
use super::*;
use std::collections::BTreeMap;
mod data;
mod dependencies;
mod entry_points;
mod groups;
mod manifest;
mod script;
mod wheelhouse;
pub use dependencies::DependencyCheck;
pub use entry_points::EntryPoint;
pub use manifest::ProjectFile;
pub use script::ScriptMetadata;

// TOML's default diagnostic can include private source lines, including
// backend settings or a URL. Only surface the line and character offset.
fn toml_position(text: &str, error: &toml::de::Error) -> (usize, usize) {
    let prefix = &text.as_bytes()[..error.span().map_or(0, |s| s.start.min(text.len()))];
    let line = prefix.iter().filter(|b| **b == b'\n').count() + 1;
    let col = String::from_utf8_lossy(prefix.rsplit(|b| *b == b'\n').next().unwrap_or_default())
        .chars()
        .count()
        + 1;
    (line, col)
}

#[derive(Clone, Serialize)]
pub struct Selected {
    root: usize,
    kind: &'static str,
    #[serde(flatten)]
    metadata: wheel::Distribution,
}

#[derive(clap::Args, Default)]
pub struct PackageOptions {
    /// Read static metadata, dependencies and entry points. Never runs the build backend.
    #[arg(long, value_name = "FILE")]
    pub pyproject: Option<PathBuf>,
    /// Source directory relative to pyproject.toml, for example src. Defaults to the project directory.
    #[arg(long, value_name = "DIR", requires = "pyproject")]
    project_root: Option<PathBuf>,
    /// Activate an optional dependency group declared by the project. Repeatable.
    #[arg(long, value_name = "NAME", requires = "pyproject")]
    extra: Vec<String>,
    /// Check the named dependency group from the project file. Includes are expanded in order.
    #[arg(long, value_name = "NAME", requires = "pyproject")]
    dependency_group: Vec<String>,
    /// Require and check a PEP 723 script metadata block in the entry file.
    #[arg(long)]
    pub(super) script_metadata: bool,
    /// Include a distribution's .dist-info metadata from a source root. Wheels include it by default.
    #[arg(long = "distribution", value_name = "NAME")]
    distributions: Vec<String>,
    /// Bundle plugin modules from selected metadata. Repeat to select additional groups or names.
    #[arg(long = "entry-point", value_name = "GROUP[=NAME]")]
    entry_points: Vec<String>,
    /// Include a source package and its non-code files recursively.
    #[arg(long = "collect-data", value_name = "PACKAGE")]
    data: Vec<String>,
    /// Validate the selected distributions and wheel roots for the target. Never installs packages.
    #[arg(long)]
    check_dependencies: bool,
    /// Also require a project dependency (PEP 508). Repeatable. Implies --check-dependencies.
    #[arg(long = "require", value_name = "REQUIREMENT")]
    requirements: Vec<String>,
    /// Select missing dependencies from local pure Python wheels. Repeat for additional directories.
    #[arg(long, value_name = "DIR")]
    pub wheelhouse: Vec<PathBuf>,
}

impl PackageOptions {
    pub fn declared_root(&self) -> Option<PathBuf> {
        let parent = self
            .pyproject
            .as_deref()?
            .parent()
            .unwrap_or(Path::new("."));
        Some(parent.join(self.project_root.as_deref().unwrap_or(Path::new("."))))
    }

    pub fn project_root(&self) -> Result<Option<PathBuf>> {
        let Some(path) = self.declared_root() else {
            return Ok(None);
        };
        let dir = path.canonicalize().with_context(|| {
            format!("[E214] missing project source directory {}", path.display())
        })?;
        ensure!(
            dir.is_dir(),
            "[E214] expected a project source directory: {}",
            path.display()
        );
        Ok(Some(dir))
    }

    // A failed check also writes a report, before the complete list of
    // protected inputs is available. Don't replace an input with the error.
    pub fn protect_report(
        &self,
        report: &Path,
        entry_root: &Path,
        roots: &[PathBuf],
    ) -> Result<()> {
        self.protect_wheels(report)?;
        if self.distributions.is_empty() && self.data.is_empty() {
            return Ok(());
        }
        let dest = crate::publish::path_key(report)?;
        let project_root = self.declared_root();
        for root in std::iter::once(entry_root)
            .chain(project_root.as_deref())
            .chain(roots.iter().map(PathBuf::as_path))
        {
            let root = crate::publish::path_key(root)?;
            let Ok(rel) = dest.strip_prefix(root) else {
                continue;
            };
            let installed = rel
                .iter()
                .next()
                .and_then(|s| s.to_str())
                .and_then(directory_name)
                .is_some_and(|key| {
                    self.distributions
                        .iter()
                        .any(|v| wheel::normalize(v) == key)
                });
            let data = self
                .data
                .iter()
                .any(|m| wheel::dotted(m) && rel.starts_with(m.replace('.', "/")));
            ensure!(
                !installed && !data,
                "[E501] refusing to overwrite package input {}",
                report.display()
            );
        }
        Ok(())
    }

    pub fn protect_wheels(&self, output: &Path) -> Result<()> {
        if !self.wheelhouse.is_empty() {
            let path = crate::publish::path_key(output)?;
            if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("whl"))
            {
                for directory in &self.wheelhouse {
                    ensure!(
                        path.parent() != Some(crate::publish::path_key(directory)?.as_path()),
                        "[E501] refusing to overwrite a wheelhouse input {}",
                        path.display()
                    );
                }
            }
        }
        Ok(())
    }

    pub(super) fn collect(
        &self,
        resolver: &mut Resolver,
        project: &mut Project,
        entry: &Entry,
        target: &str,
        project_root: Option<&Path>,
    ) -> Result<()> {
        let mut requested = BTreeSet::new();
        for name in &self.distributions {
            ensure!(
                wheel::valid_name(name),
                "[E206] invalid distribution name: {name}"
            );
            requested.insert(wheel::normalize(name));
        }
        let mut queries = entry_points::Requests::new(entry, &self.entry_points)?;
        let mut collector = data::Collector::default();
        let mut providers = BTreeMap::new();
        let mut requirements = self.requirements.clone();
        if let Some(file) = &self.pyproject {
            let root = resolver
                .paths
                .iter()
                .position(|p| Some(p.as_path()) == project_root)
                .context("[E214] missing project source root")?;
            let (record, local) = manifest::read(file, root, &self.extra, &self.dependency_group)?;
            if let Some(local) = local {
                register(&local.dist, root, "pyproject", &mut providers, project)?;
                queries.read(
                    &local.dist,
                    root,
                    local.files.get(&local.dist.entry_path()).map(Vec::as_slice),
                )?;
                requirements.extend(local.require_extras);
                collector.generated(local.files)?;
            }
            project.pyproject = Some(record);
            project.protected.push(file.canonicalize()?);
        }
        for (root, path) in resolver.paths.iter().enumerate() {
            if let Some(archive) = resolver.archives.get(&root) {
                if let Some(dist) = &archive.distribution {
                    register(dist, root, "wheel", &mut providers, project)?;
                    queries.read(dist, root, archive.file(&dist.entry_path()))?;
                }
            } else if !requested.is_empty() {
                for (dir, expected) in matching_dirs(path, &requested)? {
                    if let Some((other, _)) = providers.get(&expected) {
                        bail!(
                            "[E209] conflicting distributions for '{expected}': root {other} and root {root}"
                        );
                    }
                    let dist = collector.metadata(path, &dir)?;
                    ensure!(
                        expected == dist.canonical_name(),
                        "[E206] {} declares a different distribution '{}'",
                        dir.display(),
                        dist.name
                    );
                    register(&dist, root, "directory", &mut providers, project)?;
                    queries.read(&dist, root, collector.entry_points(&dist))?;
                }
            }
        }
        for name in requested {
            if !providers.contains_key(&name) {
                ensure!(
                    !self.wheelhouse.is_empty(),
                    "[E206] no metadata for '{name}' in the specified source roots"
                );
                requirements.push(name);
            }
        }
        if self.check_dependencies
            || self.pyproject.is_some()
            || self.script_metadata
            || !requirements.is_empty()
            || !self.wheelhouse.is_empty()
        {
            let script = project.script_metadata.as_ref();
            let groups = project
                .pyproject
                .as_ref()
                .map_or(&[][..], |file| file.dependency_groups.as_slice());
            let assess = |selected: &[Selected]| {
                dependencies::assess(target, selected, &requirements, script, groups)
            };
            let selection = if self.wheelhouse.is_empty() {
                let check = assess(&project.distributions)?;
                if !check.errors.is_empty() {
                    return Err(check.into());
                }
                wheelhouse::Selection {
                    archives: Vec::new(),
                    check,
                }
            } else {
                wheelhouse::select(
                    &self.wheelhouse,
                    resolver.paths.len(),
                    &project.distributions,
                    assess,
                )?
            };
            for (path, archive) in selection.archives {
                let root = resolver.paths.len();
                let dist = archive.distribution.as_ref().unwrap();
                register(dist, root, "wheel", &mut providers, project)?;
                queries.read(dist, root, archive.file(&dist.entry_path()))?;
                project.protected.push(path.clone());
                resolver.paths.push(path);
                resolver.archives.insert(root, archive);
            }
            project.dependency_check = Some(selection.check);
        }
        queries.resolve(resolver, project)?;
        for name in self.data.iter().collect::<BTreeSet<_>>() {
            ensure!(wheel::dotted(name), "[E205] invalid package name: {name}");
            let resolution = resolver
                .resolve(name, "<collect-data>:1:1", &["__main__".into()])?
                .map_err(|missing| {
                    anyhow::anyhow!("[E201] --collect-data requires missing module '{missing}'")
                })?;
            collector.package(resolver, name)?;
            project.edges.push(Edge {
                importer: "__main__".into(),
                target: name.clone(),
                kind: "package-data",
                lazy: true,
                resolution,
                file: "<collect-data>".into(),
                line: 1,
                column: 1,
            });
        }
        collector.finish(project);
        Ok(())
    }
}

fn directory_name(name: &str) -> Option<String> {
    let (stem, version) = name.strip_suffix(".dist-info")?.rsplit_once('-')?;
    (wheel::valid_name(stem) && !version.is_empty()).then(|| wheel::normalize(stem))
}

fn matching_dirs(root: &Path, requested: &BTreeSet<String>) -> Result<BTreeMap<PathBuf, String>> {
    let mut matches = BTreeMap::new();
    for entry in fs::read_dir(root).with_context(|| format!("[E206] reading {}", root.display()))? {
        let name = entry?.file_name();
        if let Some(key) = name.to_str().and_then(directory_name)
            && requested.contains(&key)
        {
            matches.insert(PathBuf::from(name), key);
        }
    }
    Ok(matches)
}

fn register(
    dist: &wheel::Distribution,
    root: usize,
    kind: &'static str,
    providers: &mut BTreeMap<String, (usize, String)>,
    project: &mut Project,
) -> Result<()> {
    let name = dist.canonical_name();
    if let Some((other, version)) = providers.insert(name.clone(), (root, dist.version.clone())) {
        bail!(
            "[E209] conflicting distributions for '{name}': root {other} ({version}) and root {root} ({})",
            dist.version
        )
    }
    project.distributions.push(Selected {
        root,
        kind,
        metadata: dist.clone(),
    });
    Ok(())
}
