//! Assess one complete or partial selection without importing any package.
use super::{ScriptMetadata, Selected, groups::Group};
use anyhow::Result;
use pep508_rs::{
    ExtraName, MarkerEnvironment, MarkerEnvironmentBuilder, MarkerWarningKind, Requirement,
    VersionOrUrl,
    pep440_rs::{Version, VersionSpecifiers},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fmt,
};
mod markers;

const PYTHON: &str = "3.15.3";
const APPLICATION: &str = "<project>";

#[derive(Debug, Serialize)]
pub struct DependencyCheck {
    target: String,
    python: &'static str,
    enabled_extras: BTreeMap<String, BTreeSet<ExtraName>>,
    requirements: Vec<Edge>,
    pub errors: Vec<String>,
    #[serde(skip)]
    next_missing: Option<usize>,
}

impl fmt::Display for DependencyCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.errors.join("\n"))
    }
}
impl std::error::Error for DependencyCheck {}

struct Provider {
    version: Option<Version>,
    extras: BTreeSet<ExtraName>,
}

#[derive(Debug, Serialize)]
struct Edge {
    from: String,
    name: String,
    requirement: String,
    installed: Option<String>,
    status: &'static str,
    #[serde(skip)]
    parsed: Requirement,
}

// Some invalid marker comparisons only produce warnings. Do not silently
// accept a simplified expression as the dependency.
pub(super) fn parse(raw: &str) -> Option<Requirement> {
    let mut invalid = false;
    let parsed = Requirement::parse_reporter(raw, "/", &mut |kind, _| {
        if !matches!(
            kind,
            MarkerWarningKind::DeprecatedMarkerName | MarkerWarningKind::LexicographicComparison
        ) {
            invalid = true;
        }
    });
    parsed.ok().filter(|_| !invalid)
}

impl DependencyCheck {
    // A conflicting or malformed fixed provider cannot be repaired by adding
    // more providers. Backtrack to the version that introduced the conflict.
    pub(super) fn missing(&self) -> Option<&str> {
        Some(&self.requirements[self.next_missing?].name)
    }

    pub(super) fn accepts(&self, name: &str, version: &Version) -> bool {
        self.requirements
            .iter()
            .filter(|e| e.status == "missing" && e.name == name)
            .all(|e| match &e.parsed.version_or_url {
                Some(VersionOrUrl::VersionSpecifier(spec)) => spec.contains(version),
                Some(VersionOrUrl::Url(_)) => false,
                None => true,
            })
    }

    fn python_version(&mut self, name: &str, raw: &str, env: &MarkerEnvironment) {
        match raw.parse::<VersionSpecifiers>() {
            Ok(spec) if !raw.is_empty() && spec.contains(env.python_full_version()) => {}
            Ok(_) if !raw.is_empty() => self.errors.push(format!(
                "[E213] {name} requires Python {raw}, target is {PYTHON}"
            )),
            _ => self
                .errors
                .push(format!("[E212] {name}: invalid Requires-Python")),
        }
    }

    fn provider(&mut self, selected: &Selected, env: &MarkerEnvironment) -> Provider {
        let meta = &selected.metadata;
        let name = meta.canonical_name();
        let version = meta.version.parse::<Version>().ok();
        if version.is_none() {
            self.errors
                .push(format!("[E212] {name}: invalid version '{}'", meta.version));
        }
        if let Some(raw) = &meta.requires_python {
            self.python_version(&format!("{name} {}", meta.version), raw, env);
        }
        let mut extras = BTreeSet::new();
        for raw in &meta.provides_extra {
            if let Ok(extra) = raw.parse::<ExtraName>() {
                extras.insert(extra);
            } else {
                self.errors
                    .push(format!("[E212] {name}: invalid Provides-Extra '{raw}'"));
            }
        }
        Provider { version, extras }
    }

    fn add_edges(
        &mut self,
        from: &str,
        requirements: &[String],
        providers: &BTreeMap<String, Provider>,
    ) {
        for (index, raw) in requirements.iter().enumerate() {
            let Some(parsed) = parse(raw) else {
                // A malformed direct reference can contain private URLs.
                let label = if from == APPLICATION {
                    "--require"
                } else {
                    "Requires-Dist"
                };
                self.errors.push(format!(
                    "[E212] {from}: invalid or unsupported {label} #{}",
                    index + 1
                ));
                continue;
            };
            let name = parsed.name.to_string();
            let installed = providers
                .get(&name)
                .and_then(|p| p.version.as_ref())
                .map(ToString::to_string);
            let requirement = match &parsed.version_or_url {
                Some(VersionOrUrl::Url(_)) => format!("{name} @ <direct reference>"),
                _ => raw.clone(),
            };
            self.requirements.push(Edge {
                from: from.to_owned(),
                name,
                requirement,
                installed,
                status: "inactive",
                parsed,
            });
        }
    }

    fn validate(&mut self, env: &MarkerEnvironment, providers: &BTreeMap<String, Provider>) {
        let mut edges = BTreeMap::<String, Vec<usize>>::new();
        for (index, edge) in self.requirements.iter().enumerate() {
            edges.entry(edge.from.clone()).or_default().push(index);
        }
        // Visit the base environment, then each requested extra separately. A
        // union evaluated in one step would make extra == 'a' and extra == 'b'
        // true. Inserting each pair once also terminates cycles in Requires-Dist.
        let mut queue: VecDeque<_> = edges.keys().map(|name| (name.clone(), None)).collect();
        while let Some((from, extra)) = queue.pop_front() {
            let Some(indices) = edges.get(&from) else {
                continue;
            };
            for &index in indices {
                let edge = &mut self.requirements[index];
                if !matches!(edge.status, "inactive" | "unknown-marker") {
                    continue;
                }
                match markers::applies(&edge.parsed.marker, env, extra.as_ref()) {
                    Some(false) => continue,
                    None => {
                        edge.status = "unknown-marker";
                        continue;
                    }
                    Some(true) => {}
                }
                let label = || format!("[E213] {from} requires {}", edge.requirement);
                if matches!(edge.parsed.version_or_url, Some(VersionOrUrl::Url(_))) {
                    edge.status = "direct-reference";
                    self.errors.push(format!(
                        "{}, direct references cannot be verified offline",
                        label()
                    ));
                    continue;
                }
                let Some(provider) = providers.get(&edge.name) else {
                    edge.status = "missing";
                    continue;
                };
                let Some(version) = &provider.version else {
                    edge.status = "invalid-version";
                    continue;
                };
                edge.status = "satisfied";
                if let Some(VersionOrUrl::VersionSpecifier(spec)) = &edge.parsed.version_or_url
                    && !spec.contains(version)
                {
                    edge.status = "conflict";
                    self.errors
                        .push(format!("{}, selected {} {version}", label(), edge.name));
                }
                for extra in &edge.parsed.extras {
                    if !provider.extras.contains(extra) {
                        edge.status = "missing-extra";
                        self.errors.push(format!(
                            "{}, {} {version} does not provide extra '{extra}'",
                            label(),
                            edge.name
                        ));
                    } else if self
                        .enabled_extras
                        .entry(edge.name.clone())
                        .or_default()
                        .insert(extra.clone())
                    {
                        queue.push_back((edge.name.clone(), Some(extra.clone())));
                    }
                }
            }
        }
        // Adding providers can satisfy missing edges and enable an extra
        // that makes an undecided marker true. Other errors are permanent
        // for this selection, so there is no point expanding a broken branch.
        if self.errors.is_empty() {
            self.next_missing = self.requirements.iter().position(|e| e.status == "missing");
        }
        for edge in &self.requirements {
            if edge.status == "missing" {
                self.errors.push(format!(
                    "[E213] {} requires {}, no selected distribution",
                    edge.from, edge.requirement
                ));
            } else if edge.status == "unknown-marker" {
                self.errors.push(format!(
                    "[E213] {} requires {}, target kernel release or version is unknown",
                    edge.from, edge.requirement
                ));
            }
        }
    }
}

pub(super) fn assess(
    target: &str,
    selected: &[Selected],
    requirements: &[String],
    script: Option<&ScriptMetadata>,
    groups: &[Group],
) -> Result<DependencyCheck> {
    let env: MarkerEnvironment = MarkerEnvironmentBuilder {
        implementation_name: "pyaot",
        implementation_version: PYTHON,
        os_name: "posix",
        platform_machine: target.split('-').next().unwrap_or(target),
        platform_python_implementation: "PyAOT",
        platform_release: "",
        platform_system: "Linux",
        platform_version: "",
        python_full_version: PYTHON,
        python_version: crate::LANGUAGE_TARGET,
        sys_platform: "linux",
    }
    .try_into()?;
    let mut check = DependencyCheck {
        target: target.to_owned(),
        python: PYTHON,
        enabled_extras: BTreeMap::new(),
        requirements: vec![],
        errors: vec![],
        next_missing: None,
    };
    if selected.is_empty() && requirements.is_empty() && script.is_none() && groups.is_empty() {
        check.errors.push(
            "[E212] no distributions selected, specify a wheel root or --distribution NAME".into(),
        );
    }
    let providers = selected
        .iter()
        .map(|dist| (dist.metadata.canonical_name(), check.provider(dist, &env)))
        .collect();
    check.add_edges(APPLICATION, requirements, &providers);
    if let Some(script) = script {
        if let Some(raw) = &script.requires_python {
            check.python_version("<script>", raw, &env);
        }
        check.add_edges("<script>", &script.dependencies, &providers);
    }
    for group in groups {
        check.add_edges(
            &format!("<group:{}>", group.name),
            &group.requirements,
            &providers,
        );
    }
    for dist in selected {
        check.add_edges(
            &dist.metadata.canonical_name(),
            &dist.metadata.requires_dist,
            &providers,
        );
    }
    check.validate(&env, &providers);
    Ok(check)
}
