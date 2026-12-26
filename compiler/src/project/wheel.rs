//! Read wheel metadata as data only. A console script may call a dotted
//! attribute in its own distribution. No setup scripts or plugins run here.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Serialize)]
pub(super) struct Distribution {
    pub name: String,
    pub version: String,
    pub requires_python: Option<String>,
    pub requires_dist: Vec<String>,
    pub provides_extra: Vec<String>,
    #[serde(skip)]
    directory: PathBuf,
}

impl Distribution {
    pub fn read(directory: PathBuf, files: &BTreeMap<PathBuf, Vec<u8>>) -> Result<Self> {
        let data = files
            .get(&directory.join("METADATA"))
            .context("[E206] wheel is missing METADATA")?;
        let metadata = std::str::from_utf8(data).context("[E206] invalid METADATA encoding")?;
        let mut name = None;
        let mut version = None;
        let mut requires_python = None;
        let mut requires_dist = vec![];
        let mut provides_extra = vec![];
        let mut previous: Option<&mut String> = None;
        for line in metadata.lines().take_while(|line| !line.is_empty()) {
            if line.starts_with([' ', '\t']) {
                if let Some(value) = previous.as_mut() {
                    value.push(' ');
                    value.push_str(line.trim());
                }
                continue;
            }
            previous = None;
            let Some((key, text)) = line.split_once(':') else {
                continue;
            };
            let value = text.trim().to_owned();
            match key.to_ascii_lowercase().as_str() {
                "name" => ensure!(
                    name.replace(value).is_none(),
                    "[E206] duplicate Name in wheel METADATA"
                ),
                "version" => ensure!(
                    version.replace(value).is_none(),
                    "[E206] duplicate Version in wheel METADATA"
                ),
                "requires-python" => {
                    ensure!(
                        requires_python.replace(value).is_none(),
                        "[E206] duplicate Requires-Python in METADATA"
                    );
                    previous = requires_python.as_mut();
                }
                "requires-dist" => {
                    requires_dist.push(value);
                    previous = requires_dist.last_mut();
                }
                "provides-extra" => {
                    provides_extra.push(value);
                    previous = provides_extra.last_mut();
                }
                _ => {}
            }
        }
        let name = name.context("[E206] missing Name in wheel METADATA")?;
        let version = version.context("[E206] missing Version in wheel METADATA")?;
        ensure!(
            valid_name(&name) && !version.is_empty() && !version.chars().any(char::is_whitespace),
            "[E206] invalid distribution name or version in wheel METADATA"
        );
        Ok(Self {
            name,
            version,
            requires_python,
            requires_dist,
            provides_extra,
            directory,
        })
    }

    pub fn canonical_name(&self) -> String {
        normalize(&self.name)
    }

    pub fn entry_path(&self) -> PathBuf {
        self.directory.join("entry_points.txt")
    }

    pub fn wheel_path(&self) -> PathBuf {
        self.directory.join("WHEEL")
    }
}

pub fn normalize(name: &str) -> String {
    name.split(['-', '_', '.'])
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase()
}

pub fn valid_name(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

pub fn dotted(s: &str) -> bool {
    s.split('.').all(|part| {
        part.chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
            && part.chars().all(|c| c.is_alphanumeric() || c == '_')
    })
}

#[derive(Clone, Debug, Serialize)]
pub struct ConsoleScript {
    pub name: String,
    pub root: usize,
    pub distribution: String,
    pub version: String,
    pub module: String,
    pub callable: String,
}
impl ConsoleScript {
    pub fn source(&self) -> Result<String> {
        // Serialize only data literals. Neither module nor attribute is used
        // as Python syntax, and the resulting stub is compiled ahead of time.
        let module = serde_json::to_string(&self.module)?;
        let mut stub = format!(
            "if __name__ == '__main__':\n    _entry = __import__({module}, fromlist=('__name__',))\n"
        );
        for part in self.callable.split('.') {
            let name = serde_json::to_string(part)?;
            stub.push_str(&format!("    _entry = getattr(_entry, {name})\n"));
        }
        stub.push_str("    raise SystemExit(_entry())\n");
        Ok(stub)
    }
}
