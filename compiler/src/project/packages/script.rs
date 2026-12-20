//! Opt-in textual scan of PEP 723 blocks in the already decoded entry file.
use super::*;

#[derive(Serialize)]
pub struct ScriptMetadata {
    first_line: usize,
    last_line: usize,
    pub(super) requires_python: Option<String>,
    #[serde(skip)]
    pub(super) dependencies: Vec<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Fields {
    requires_python: Option<String>,
    #[serde(default)]
    dependencies: Vec<String>,
    #[serde(rename = "tool")]
    _tool: Option<toml::Table>,
}

fn header(line: &str) -> Option<&str> {
    line.strip_prefix("# /// ")
        .filter(|s| !s.is_empty() && s.bytes().all(|ch| ch.is_ascii_alphanumeric() || ch == b'-'))
}

fn content(line: &str) -> Option<&str> {
    if line == "#" {
        Some("")
    } else {
        line.strip_prefix("# ")
    }
}

impl ScriptMetadata {
    pub(in crate::project) fn parse(file: &str, text: &str) -> Result<Self> {
        let lines: Vec<_> = text.lines().collect();
        let mut found = None;
        let mut i = 0;
        while i < lines.len() {
            let Some(kind) = header(lines[i]) else {
                i += 1;
                continue;
            };
            let first = i;
            i += 1;
            let mut end = None;
            // The final delimiter wins within a comment run. An earlier
            // delimiter might be literal content of a multiline TOML string.
            while i < lines.len() && content(lines[i]).is_some() {
                if lines[i] == "# ///" {
                    end = Some(i);
                } else if end.is_some() && header(lines[i]).is_some() {
                    break;
                }
                i += 1;
            }
            let Some(last) = end else { continue };
            if kind != "script" {
                continue;
            }
            ensure!(
                found.replace((first, last)).is_none(),
                "{file}:{}:1 [E215] multiple script metadata blocks",
                first + 1
            );
        }
        let (first, last) = found.with_context(|| {
            format!("{file}:1:1 [E215] --script-metadata requires a complete # /// script block")
        })?;
        let mut body = String::new();
        for line in &lines[first + 1..last] {
            let value = content(line).unwrap();
            ensure!(
                body.len() + value.len() < 4 * 1024 * 1024,
                "{file}:{}:1 [E215] script metadata exceeds 4 MiB",
                first + 1
            );
            body.push_str(value);
            body.push('\n');
        }
        let fields: Fields = toml::from_str(&body).map_err(|error: toml::de::Error| {
            let (line, column) = super::toml_position(&body, &error);
            let number = first + 1 + line;
            let col = match lines.get(number - 1) {
                Some(&"#") => 2,
                Some(&"# ///") | None => 1,
                _ => column + 2,
            };
            anyhow::anyhow!(
                "{file}:{number}:{col} [E215] invalid inline script metadata or field type"
            )
        })?;
        Ok(Self {
            first_line: first + 1,
            last_line: last + 1,
            requires_python: fields.requires_python,
            dependencies: fields.dependencies,
        })
    }
}
