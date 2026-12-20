//! Entry points are metadata. Resolve their modules now, but leave attribute
//! lookup and factory invocation to importlib.metadata.EntryPoint.load().
use super::super::*;
use wheel::{ConsoleScript, Distribution};

#[derive(Serialize)]
pub struct EntryPoint {
    pub group: String,
    pub name: String,
    pub module: String,
    pub attribute: Option<String>,
    pub distribution: String,
    pub version: String,
    pub root: usize,
    pub file: String,
    pub line: u32,
}

struct Selector<'a> {
    group: &'a str,
    name: Option<&'a str>,
    matched: bool,
}

pub(super) struct Requests<'a> {
    selectors: Vec<Selector<'a>>,
    command: Option<&'a str>,
    script: Option<ConsoleScript>,
    plugins: Vec<EntryPoint>,
}

pub(super) fn parse_target(value: &str) -> Result<(&str, Option<&str>), &'static str> {
    // Optional extras are requirements for the caller. They do not change
    // the module or attribute and cannot trigger installation.
    let target = match value.split_once('[') {
        None => value.trim(),
        Some((target, extras)) => {
            let extras = extras.trim().strip_suffix(']').unwrap_or("");
            if !extras.split(',').all(|part| wheel::valid_name(part.trim())) {
                return Err("invalid extras");
            }
            target.trim()
        }
    };
    let pair = match target.split_once(':') {
        Some((module, attr)) => (module.trim(), Some(attr.trim())),
        None => (target, None),
    };
    if !wheel::dotted(pair.0) || !pair.1.is_none_or(wheel::dotted) {
        return Err("invalid entry point target");
    }
    Ok(pair)
}

impl<'a> Requests<'a> {
    pub fn new(entry: &'a Entry, queries: &'a [String]) -> Result<Self> {
        let mut selectors = Vec::new();
        for query in queries {
            let (group, name) = match query.split_once('=') {
                Some((group, name)) => (group, Some(name)),
                None => (query.as_str(), None),
            };
            ensure!(
                !group.is_empty()
                    && !group.contains(['[', ']', ' ', '\n', '\r'])
                    && name.is_none_or(|n| !n.trim().is_empty() && !n.contains('=')),
                "[E211] expected GROUP or GROUP=NAME, got '{query}'"
            );
            selectors.push(Selector {
                group,
                name,
                matched: false,
            });
        }
        Ok(Self {
            selectors,
            command: match &entry.kind {
                EntryKind::Console(name) => Some(name),
                _ => None,
            },
            script: None,
            plugins: Vec::new(),
        })
    }

    pub fn read(&mut self, dist: &Distribution, root: usize, bytes: Option<&[u8]>) -> Result<()> {
        if self.command.is_none() && self.selectors.is_empty() {
            return Ok(());
        }
        let Some(bytes) = bytes else { return Ok(()) };
        let metadata =
            std::str::from_utf8(bytes).context("[E210] invalid entry_points.txt encoding")?;
        let mut group = "";
        let mut seen = BTreeSet::new();
        for (index, line) in metadata.lines().map(str::trim).enumerate() {
            if let Some(header) = line.strip_prefix('[') {
                group = header.strip_suffix(']').unwrap_or("").trim();
                continue;
            }
            if line.is_empty() || line.starts_with(['#', ';']) {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let console = group == "console_scripts" && self.command == Some(key);
            let mut plugin = false;
            for selector in &mut self.selectors {
                if group == selector.group && selector.name.is_none_or(|name| key == name) {
                    selector.matched = true;
                    plugin = true;
                }
            }
            if !console && !plugin {
                continue;
            }
            let file = dist.entry_path().to_string_lossy().into_owned();
            let line = u32::try_from(index + 1).context("[E211] too many entry points")?;
            let code = if console { "E210" } else { "E211" };
            ensure!(
                !key.is_empty() && seen.insert((group, key)),
                "{file}:{line}:1 [{code}] empty or duplicate entry point '{group}={key}' in {}",
                dist.name
            );
            let (module, attribute) = parse_target(value).map_err(|reason| {
                anyhow::anyhow!("{file}:{line}:1 [{code}] {reason} in '{value}'")
            })?;
            if console {
                let callable = attribute
                    .with_context(|| format!("[E210] expected module:callable for '{key}'"))?;
                ensure!(
                    self.script.is_none(),
                    "[E210] ambiguous console script '{key}'"
                );
                self.script = Some(ConsoleScript {
                    name: key.into(),
                    root,
                    distribution: dist.name.clone(),
                    version: dist.version.clone(),
                    module: module.into(),
                    callable: callable.into(),
                });
            }
            if plugin {
                self.plugins.push(EntryPoint {
                    group: group.into(),
                    name: key.into(),
                    root,
                    distribution: dist.name.clone(),
                    version: dist.version.clone(),
                    module: module.into(),
                    attribute: attribute.map(Into::into),
                    file,
                    line,
                });
            }
        }
        Ok(())
    }

    pub fn resolve(self, resolver: &mut Resolver, project: &mut Project) -> Result<()> {
        if let Some(command) = self.command {
            let script = self.script.with_context(|| {
                format!("[E210] no selected distribution provides console script '{command}'")
            })?;
            project.console_script = Some(resolver.resolve_console(script)?);
        }
        for query in &self.selectors {
            if !query.matched {
                let group = query.group;
                let selector = query
                    .name
                    .map_or_else(|| group.to_owned(), |n| format!("{group}={n}"));
                bail!(
                    "[E211] entry point '{selector}' not found in wheels or --distribution metadata"
                );
            }
        }
        for plugin in &self.plugins {
            let location = format!("{}:{}:1", plugin.file, plugin.line);
            let label = format!("{}={}", plugin.group, plugin.name);
            let resolution = resolver.resolve(&plugin.module, &location, &[format!("<entry-point:{label}>")])?
                .map_err(|missing|anyhow::anyhow!("{location} [E211] entry point '{label}' requires missing module '{missing}'"))?;
            ensure!(
                resolver.origins[&plugin.module]
                    .roots()
                    .contains(&plugin.root),
                "{location} [E211] entry point '{label}' target '{}' is shadowed or outside its distribution root",
                plugin.module
            );
            project.edges.push(Edge {
                importer: plugin.distribution.clone(),
                target: plugin.module.clone(),
                kind: "entry-point",
                lazy: true,
                resolution,
                file: plugin.file.clone(),
                line: plugin.line,
                column: 1,
            });
        }
        project.entry_points = self.plugins;
        Ok(())
    }
}
