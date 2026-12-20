//! Collect direct dynamic code calls during scope-aware lowering. A blocked
//! unit is discarded before optimization and code generation.
use crate::project::{Adapter, Project, Source};
use clap::ValueEnum;
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::HashSet, fmt};

#[derive(Debug)]
struct Site {
    module: String,
    line: u32,
    callee: String,
    context: String,
}

#[derive(Debug, Serialize)]
struct Candidate {
    name: Adapter,
    version: &'static str,
    module: &'static str,
    source_sha256: &'static str,
    sites: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Blockers {
    seen: HashSet<(String, usize)>,
    calls: Vec<Site>,
    candidates: Vec<Candidate>,
    stopped: Option<String>,
}

impl Blockers {
    pub fn record(&mut self, source: &Source, offset: usize, callee: &str) {
        // A finally suite can be lowered into several exit paths.
        if !self.seen.insert((source.module.clone(), offset)) {
            return;
        }
        let (line, col) = source.loc(offset);
        let msg = format!(
            "{}:{line}:{col} [E301] dynamic code execution via builtin '{callee}' requires an interpreter and is not supported",
            source.file
        );
        let context = if source.chain.is_empty() {
            msg
        } else {
            format!("{}: {msg}", source.chain)
        };
        self.calls.push(Site {
            module: source.module.clone(),
            line,
            callee: callee.to_owned(),
            context,
        });
    }

    pub fn finish(self, result: anyhow::Result<()>) -> anyhow::Result<()> {
        if self.calls.is_empty() {
            return result;
        }
        let stopped = result.err().map(|e| format!("{e:#}"));
        Err(Self { stopped, ..self }.into())
    }

    pub fn suggest(&mut self, project: &Project) {
        // Only offer a recipe for the exact selected file and edited lines.
        for &name in Adapter::value_variants() {
            if project.adapters.iter().any(|a| a.name == name) {
                continue;
            }
            for recipe in name.recipes() {
                let count = self
                    .calls
                    .iter()
                    .filter(|site| site.module == recipe.module && recipe.covers(site.line))
                    .count();
                if count > 0
                    && project.inputs.iter().any(|src| {
                        src.module == recipe.module && src.sha256 == recipe.source_sha256
                    })
                {
                    self.candidates.push(Candidate {
                        name,
                        version: recipe.version,
                        module: recipe.module,
                        source_sha256: recipe.source_sha256,
                        sites: count,
                    });
                }
            }
        }
    }

    pub fn report(&self) -> Value {
        let mut diagnostics: Vec<_> = self
            .calls
            .iter()
            .map(|site| {
                let mut item = super::located(&site.context);
                item["module"] = json!(site.module);
                item["builtin"] = json!(site.callee);
                item
            })
            .collect();
        if let Some(stopped) = &self.stopped {
            diagnostics.push(super::located(stopped));
        }
        json!({
            "format":1, "status":"failed", "diagnostic":self.to_string(),
            "diagnostics":diagnostics,
            "dynamic_code":{"calls":self.calls.len(), "scan_complete":self.stopped.is_none(),
                "adapter_candidates":self.candidates}
        })
    }
}

impl fmt::Display for Blockers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, site) in self.calls.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            f.write_str(&site.context)?;
        }
        if let Some(stopped) = &self.stopped {
            write!(f, "\n{stopped}")?;
        }
        if !self.candidates.is_empty() {
            write!(f, "\nReview optional source adapters")?;
            let mut last = None;
            for c in &self.candidates {
                if last != Some(c.name)
                    && let Some(value) = c.name.to_possible_value()
                {
                    write!(f, " --adapter {}", value.get_name())?;
                    last = Some(c.name);
                }
            }
        }
        Ok(())
    }
}

impl std::error::Error for Blockers {}
