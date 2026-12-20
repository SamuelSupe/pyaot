//! Project metadata is an input to the same checks as a wheel. Materialize
//! just the fields used for local discovery. No build hook is imported.
use super::*;
use pep508_rs::{ExtraName, VersionOrUrl, pep440_rs::Version};
use serde::Deserialize;
use std::{fmt::Write as _, io::Read as _};

#[derive(Serialize)]
pub struct ProjectFile {
    file: PathBuf,
    sha256: String,
    root: usize,
    extras: BTreeSet<ExtraName>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) dependency_groups: Vec<groups::Group>,
}

pub(super) struct Local {
    pub dist: wheel::Distribution,
    pub files: BTreeMap<PathBuf, Vec<u8>>,
    pub require_extras: Option<String>,
}

#[derive(Deserialize)]
struct Document {
    project: Option<Fields>,
    #[serde(rename = "dependency-groups")]
    dependency_groups: Option<toml::Value>,
}

type Targets = BTreeMap<String, String>;

#[derive(Deserialize, Default)]
#[serde(rename_all = "kebab-case", default)]
struct Fields {
    name: String,
    version: String,
    description: Option<String>,
    dynamic: Vec<String>,
    requires_python: Option<String>,
    dependencies: Vec<String>,
    optional_dependencies: BTreeMap<String, Vec<String>>,
    scripts: Targets,
    gui_scripts: Targets,
    entry_points: BTreeMap<String, Targets>,
}

fn single_line(text: &str) -> bool {
    !text.is_empty() && !text.chars().any(char::is_control)
}

fn header(metadata: &mut String, key: &str, value: &str) -> Result<()> {
    ensure!(
        single_line(value),
        "[E214] invalid {key} field in project metadata"
    );
    writeln!(metadata, "{key}: {value}")?;
    Ok(())
}

fn dependency(metadata: &mut String, text: &str, extra: Option<&ExtraName>) -> Result<()> {
    let parsed =
        dependencies::parse(text).context("[E212] invalid dependency in pyproject.toml")?;
    // A local wheel has a verifiable version, a URL does not. Never embed
    // project URLs (which may include credentials) in generated assets.
    ensure!(
        !matches!(parsed.version_or_url, Some(VersionOrUrl::Url(_))),
        "[E213] project dependency {} uses an unverifiable direct reference",
        parsed.name
    );
    let Some(extra) = extra else {
        return header(metadata, "Requires-Dist", text);
    };
    // Keep the original marker spelling. In particular an existing "or"
    // must be evaluated inside the extra condition, not alongside it.
    let (req, condition) = match text.split_once(';') {
        Some((req, marker)) => (req.trim_end(), format!("({}) and ", marker.trim())),
        None => (text, String::new()),
    };
    header(
        metadata,
        "Requires-Dist",
        &format!("{req} ; {condition}extra == '{extra}'"),
    )
}

impl Fields {
    fn metadata(&self, version: &Version) -> Result<String> {
        let mut out = String::from("Metadata-Version: 2.4\n");
        header(&mut out, "Name", &self.name)?;
        header(&mut out, "Version", &version.to_string())?;
        if let Some(desc) = self.description.as_deref().filter(|s| !s.is_empty()) {
            header(&mut out, "Summary", desc)?;
        }
        if let Some(spec) = &self.requires_python {
            header(&mut out, "Requires-Python", spec)?;
        }
        for req in &self.dependencies {
            dependency(&mut out, req, None)?;
        }
        let mut seen = BTreeSet::new();
        for (key, requirements) in &self.optional_dependencies {
            let extra = key
                .parse::<ExtraName>()
                .map_err(|_| anyhow::anyhow!("[E214] invalid optional-dependencies group name"))?;
            ensure!(
                seen.insert(extra.clone()),
                "[E214] duplicate normalized extra '{extra}'"
            );
            header(&mut out, "Provides-Extra", extra.as_ref())?;
            for req in requirements {
                dependency(&mut out, req, Some(&extra))?;
            }
        }
        Ok(out)
    }

    fn entries(mut self) -> Result<String> {
        for (name, targets) in [
            ("console_scripts", self.scripts),
            ("gui_scripts", self.gui_scripts),
        ] {
            ensure!(
                self.entry_points.insert(name.into(), targets).is_none(),
                "[E214] reserved group '{name}' in project.entry-points"
            );
        }
        let mut out = String::new();
        for (group, targets) in self.entry_points {
            ensure!(
                group
                    .split('.')
                    .all(|s| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_')),
                "[E214] invalid project entry point group"
            );
            if targets.is_empty() {
                continue;
            }
            writeln!(out, "[{group}]")?;
            let command = matches!(group.as_str(), "console_scripts" | "gui_scripts");
            for (key, value) in targets {
                ensure!(
                    single_line(&key)
                        && key == key.trim()
                        && !key.contains('=')
                        && !key.starts_with(['[', '#', ';'])
                        && single_line(&value),
                    "[E214] invalid entry in group '{group}'"
                );
                let (_, attr) = entry_points::parse_target(&value)
                    .map_err(|reason| anyhow::anyhow!("[E214] {reason} for '{group}={key}'"))?;
                ensure!(
                    !command || (wheel::valid_name(&key) && attr.is_some()),
                    "[E214] script '{key}' requires a valid command name and module:callable"
                );
                writeln!(out, "{key} = {}", value.trim())?;
            }
        }
        Ok(out)
    }
}

pub(super) fn read(
    file: &Path,
    root: usize,
    extras: &[String],
    groups: &[String],
) -> Result<(ProjectFile, Option<Local>)> {
    const LIMIT: u64 = 4 * 1024 * 1024;
    ensure!(
        file.symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= LIMIT),
        "[E214] expected a regular project file of at most 4 MiB: {}",
        file.display()
    );
    let mut text = String::new();
    fs::File::open(file)?
        .take(LIMIT + 1)
        .read_to_string(&mut text)
        .context("[E214] expected a UTF-8 project file")?;
    ensure!(
        text.len() as u64 <= LIMIT,
        "[E214] project file exceeds 4 MiB"
    );
    let doc: Document = toml::from_str(&text).map_err(|e: toml::de::Error| {
        let (line, col) = super::toml_position(&text, &e);
        anyhow::anyhow!(
            "{}:{line}:{col} [E214] invalid TOML or project field type",
            file.display()
        )
    })?;
    let extras = extras
        .iter()
        .map(|key| key.parse::<ExtraName>())
        .collect::<Result<BTreeSet<_>, _>>()
        .map_err(|_| anyhow::anyhow!("[E214] invalid --extra name"))?;
    let record = ProjectFile {
        file: file.to_owned(),
        sha256: sha(text.as_bytes()),
        root,
        extras,
        dependency_groups: groups::select(doc.dependency_groups.as_ref(), groups)?,
    };
    let Some(fields) = doc.project else {
        ensure!(
            !groups.is_empty() && record.extras.is_empty(),
            "[E214] missing [project] table"
        );
        return Ok((record, None));
    };
    ensure!(
        fields.dynamic.is_empty(),
        "[E214] dynamic project metadata requires a build backend; supply a wheel with resolved metadata instead"
    );
    ensure!(
        wheel::valid_name(&fields.name),
        "[E214] expected a static project name"
    );
    let version = fields
        .version
        .parse::<Version>()
        .map_err(|_| anyhow::anyhow!("[E214] expected a static project version"))?;
    let stem = wheel::normalize(&fields.name).replace('-', "_");
    let directory = PathBuf::from(format!("{stem}-{version}.dist-info"));
    let mut files = BTreeMap::new();
    files.insert(
        directory.join("METADATA"),
        fields.metadata(&version)?.into_bytes(),
    );
    let entries = fields.entries()?;
    if !entries.is_empty() {
        files.insert(directory.join("entry_points.txt"), entries.into_bytes());
    }
    let dist = wheel::Distribution::read(directory, &files)?;
    let extras = &record.extras;
    let require_extras = (!extras.is_empty()).then(|| {
        let names = extras
            .iter()
            .map(ExtraName::as_ref)
            .collect::<Vec<&str>>()
            .join(",");
        format!("{}[{names}]", dist.canonical_name())
    });
    Ok((
        record,
        Some(Local {
            dist,
            files,
            require_extras,
        }),
    ))
}
