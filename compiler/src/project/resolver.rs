//! Resolve each child inside its parent's chosen search paths. A regular
//! package on one root must not pick up siblings from another root. Namespace
//! packages keep all contributing roots, in command line order.
use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) enum Origin {
    File {
        file: PathBuf,
        root: usize,
        package: bool,
    },
    Namespace(Vec<usize>),
    Bundled {
        package: bool,
    },
    Native,
    Main,
    Console(wheel::ConsoleScript),
}
impl Origin {
    pub fn package(&self) -> bool {
        matches!(
            self,
            Self::File { package: true, .. } | Self::Namespace(_) | Self::Bundled { package: true }
        )
    }
    pub fn kind(&self) -> &'static str {
        match self {
            Self::File { .. } => "source",
            Self::Namespace(_) => "namespace",
            Self::Bundled { .. } => "bundled",
            Self::Native => "native",
            Self::Main => "entry",
            Self::Console(_) => "console-script",
        }
    }
    pub fn roots(&self) -> Vec<usize> {
        match self {
            Self::File { root, .. } => vec![*root],
            Self::Namespace(ids) => ids.clone(),
            _ => vec![],
        }
    }
}
pub(super) fn extension_name(file: &Path, part: &str) -> bool {
    let Some(name) = file.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let Some(suffix) = name.strip_prefix(part).and_then(|s| s.strip_prefix('.')) else {
        return false;
    };
    matches!(suffix, "so" | "pyd" | "pyc")
        || (suffix.starts_with("cpython-")
            || suffix.starts_with("abi3.")
            || suffix.starts_with("cp3"))
            && (suffix.ends_with(".so") || suffix.ends_with(".pyd"))
}

pub(super) struct Decoded {
    pub file: String,
    pub digest: String,
    pub text: String,
    pub encoding: &'static str,
}

pub(super) struct Resolver {
    pub archives: BTreeMap<usize, archive::Archive>,
    pub(super) paths: Vec<PathBuf>,
    pub origins: BTreeMap<String, Origin>,
    pub queue: VecDeque<(String, Vec<String>)>,
}
impl Resolver {
    pub fn new(entry: &Entry, roots: &[PathBuf]) -> Result<Self> {
        let primary = match &entry.kind {
            EntryKind::Application(path) => path,
            _ => &entry.root,
        };
        let mut paths = vec![primary.clone()];
        let mut archives = BTreeMap::new();
        if primary.is_file() {
            archives.insert(0, archive::Archive::open(primary, 0)?);
        }
        for dir in roots {
            let path = dir
                .canonicalize()
                .with_context(|| format!("[E200] cannot open source root {}", dir.display()))?;
            if paths.contains(&path) {
                continue;
            }
            if path.is_file() {
                archives.insert(paths.len(), archive::Archive::open(&path, paths.len())?);
            } else {
                ensure!(
                    path.is_dir(),
                    "[E200] expected directory or archive: {}",
                    dir.display()
                );
            }
            paths.push(path);
        }

        let mut queue = VecDeque::new();
        let script = match &entry.kind {
            EntryKind::Script(file) => Some(file.clone()),
            EntryKind::Application(path) => {
                let main = path.join("__main__.py");
                if let Some(archive) = archives.get(&0) {
                    ensure!(
                        archive.file(Path::new("__main__.py")).is_some(),
                        "[E208] application archive is missing __main__.py"
                    );
                } else {
                    ensure!(
                        main.is_file(),
                        "[E208] application directory is missing __main__.py"
                    );
                    ensure!(
                        main.canonicalize()?.starts_with(path),
                        "[E204] application entry leaves its source root"
                    );
                }
                Some(main)
            }
            _ => None,
        };
        let main = if let Some(file) = script {
            queue.push_back(("__main__".to_owned(), Vec::new()));
            Origin::File {
                file,
                root: 0,
                package: false,
            }
        } else {
            // The runtime registers __main__ before importing the parent
            // package. The actual initializer keeps its fully qualified name.
            Origin::Main
        };
        Ok(Self {
            paths,
            archives,
            origins: BTreeMap::from([("__main__".to_owned(), main)]),
            queue,
        })
    }
    pub fn resolve_console(
        &mut self,
        script: wheel::ConsoleScript,
    ) -> Result<wheel::ConsoleScript> {
        let name = &script.name;
        let module = &script.module;
        if let Err(missing) =
            self.resolve(module, "<console-script>:1:1", &["__main__".to_owned()])?
        {
            bail!("[E210] console script '{name}' requires missing module '{missing}'")
        }
        ensure!(
            matches!(&self.origins[module],Origin::File{root,..} if *root==script.root),
            "[E210] console script '{name}' target '{module}' is shadowed or outside its distribution root"
        );
        self.origins
            .insert("__main__".to_owned(), Origin::Console(script.clone()));
        self.queue.push_front(("__main__".to_owned(), Vec::new()));
        Ok(script)
    }
    pub fn resolve_entry(&mut self, requested: &str) -> Result<String> {
        let mut name = requested.to_owned();
        let chain = ["__main__".to_owned()];
        // Module entry uses sys.argv before executing package code.
        let _ = self.resolve("sys", "<entry>:1:1", &chain)?;
        for _ in 0..2 {
            if let Err(missing) = self.resolve(&name, "<entry>:1:1", &chain)? {
                bail!("<entry>:1:1 [E208] cannot run '{requested}': module '{missing}' not found")
            }
            let origin = &self.origins[&name];
            if origin.package() {
                ensure!(
                    !name.ends_with(".__main__"),
                    "<entry>:1:1 [E208] '{name}' is itself a package"
                );
                name.push_str(".__main__");
            } else {
                ensure!(
                    matches!(origin, Origin::File { .. } | Origin::Bundled { .. }),
                    "<entry>:1:1 [E208] '{name}' has no Python module initializer"
                );
                return Ok(name);
            }
        }
        unreachable!("a package may resolve only one __main__ child")
    }
    pub fn decoded(&self, name: &str, origin: &Origin) -> Result<Decoded> {
        let (file, bytes) = self.read(name, origin)?;
        let (text, encoding) = decode(&file, &bytes)?;
        Ok(Decoded {
            file,
            digest: sha(&bytes),
            text,
            encoding,
        })
    }

    fn read(&self, name: &str, origin: &Origin) -> Result<(String, Vec<u8>)> {
        Ok(match origin {
            Origin::File { file, root, .. } => {
                let id = file
                    .strip_prefix(&self.paths[*root])
                    .unwrap_or(file)
                    .to_string_lossy()
                    .into_owned();
                let contents = if let Some(archive) = self.archives.get(root) {
                    archive
                        .file(Path::new(&id))
                        .context("[E206] missing archive member")?
                        .to_vec()
                } else {
                    fs::read(file)
                        .with_context(|| format!("[E200] cannot read {}", file.display()))?
                };
                (id, contents)
            }
            Origin::Bundled { package } => {
                let path = name.replace('.', "/");
                let file = if *package {
                    format!("<stdlib>/{path}/__init__.py")
                } else {
                    format!("<stdlib>/{path}.py")
                };
                (
                    file,
                    crate::bundled::source(name).unwrap().as_bytes().to_vec(),
                )
            }
            Origin::Namespace(_) => (
                format!("<namespace>/{}", name.replace('.', "/")),
                Vec::new(),
            ),
            Origin::Console(script) => (
                format!("<console-script>/{}.py", script.name),
                script.source()?.into_bytes(),
            ),
            Origin::Native | Origin::Main => unreachable!("no source initializer"),
        })
    }
    fn extension(stem: &Path, part: &str) -> Option<PathBuf> {
        let mut paths = fs::read_dir(stem.parent()?)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .filter(|file| file.is_file() && extension_name(file, part))
            .collect::<Vec<_>>();
        paths.sort();
        paths.into_iter().next()
    }
    fn search(&self, full: &str, location: &str, chain: &[String]) -> Result<Option<Origin>> {
        if matches!(
            full,
            "time" | "_thread" | "_datetime" | "_osrecords" | "itertools" | "_ast"
        ) {
            return Ok(Some(Origin::Bundled { package: false }));
        }
        if matches!(
            full,
            "sys"
                | "builtins"
                | "marshal"
                | "_locale"
                | "_operator"
                | "_string"
                | "_types"
                | "_net"
                | "_posixsubprocess"
                | "_select"
                | "_native_io"
                | "_native_importlib"
                | "_native_hashlib"
                | "_sre"
                | "posix"
                | "errno"
                | "_zlib"
                | "_clock"
                | "_signal"
                | "_native_context"
                | "gc"
                | "atexit"
                | "_weakref"
                | "_typing"
                | "_functools"
                | "_array"
                | "_itertools"
                | "_annotationlib"
                | "_asyncio"
        ) {
            return Ok(Some(Origin::Native));
        }
        let mut allow_std = true;
        let mut roots = vec![];
        let part = if let Some((parent, part)) = full.rsplit_once('.') {
            match self.origins.get(parent) {
                Some(Origin::File {
                    root,
                    package: true,
                    ..
                }) => {
                    roots.push(*root);
                    allow_std = false
                }
                Some(Origin::Namespace(paths)) => {
                    roots = paths.clone();
                    allow_std = false
                }
                Some(Origin::Bundled { package: false }) if full == "os.path" => {}
                Some(Origin::Bundled { package: true } | Origin::Native) => {}
                _ => return Ok(None),
            }
            part
        } else {
            roots.extend(0..self.paths.len());
            full
        };
        let mut namespace = Vec::new();
        for root in roots {
            let base = &self.paths[root];
            let rel = PathBuf::from(full.replace('.', "/"));
            if let Some(archive) = self.archives.get(&root) {
                for (file, package) in [
                    (rel.join("__init__.py"), true),
                    (rel.with_extension("py"), false),
                ] {
                    if archive.file(&file).is_some() {
                        return Ok(Some(Origin::File {
                            file: base.join(file),
                            root,
                            package,
                        }));
                    }
                }
                if let Some(file) = archive.extension(&rel, part) {
                    bail!(
                        "{location} [E302] {} -> {full}: CPython extension or bytecode {}!{} cannot be linked",
                        chain.join(" -> "),
                        base.display(),
                        file.display()
                    );
                }
                if archive.is_dir(&rel) {
                    namespace.push(root);
                }
                continue;
            }
            let stem = base.join(rel);
            let init = stem.join("__init__.py");
            let py = stem.with_extension("py");
            let candidate = if init.is_file() {
                Some((init, true))
            } else if py.is_file() {
                Some((py, false))
            } else {
                None
            };
            if let Some((file, package)) = candidate {
                let canonical = file.canonicalize()?;
                ensure!(
                    canonical.starts_with(base),
                    "{location} [E204] path {} leaves source root",
                    file.display()
                );
                return Ok(Some(Origin::File {
                    file: canonical,
                    root,
                    package,
                }));
            }
            if let Some(p) = Self::extension(&stem, part) {
                bail!(
                    "{location} [E302] {} -> {full}: CPython extension or bytecode {} cannot be linked",
                    chain.join(" -> "),
                    p.display()
                )
            }
            if stem.is_dir() {
                ensure!(
                    stem.canonicalize()?.starts_with(base),
                    "{location} [E204] path {} leaves source root",
                    stem.display()
                );
                namespace.push(root);
            }
        }
        if allow_std {
            if crate::bundled::source(full).is_some() {
                return Ok(Some(Origin::Bundled {
                    package: crate::bundled::package(full),
                }));
            }
            if pyaot_abi::MODULES.contains(&full) {
                return Ok(Some(Origin::Native));
            }
        }
        Ok((!namespace.is_empty()).then_some(Origin::Namespace(namespace)))
    }
    pub fn resolve(
        &mut self,
        target: &str,
        location: &str,
        chain: &[String],
    ) -> Result<Result<&'static str, String>> {
        let mut full = String::new();
        for part in target.split('.') {
            if !full.is_empty() {
                full.push('.');
            }
            full.push_str(part);
            if self.origins.contains_key(&full) {
                continue;
            }
            let Some(origin) = self.search(&full, location, chain)? else {
                return Ok(Err(full));
            };
            if !matches!(origin, Origin::Native) {
                self.queue.push_back((full.clone(), chain.to_vec()))
            }
            self.origins.insert(full.clone(), origin);
            if matches!(full.as_str(), "posix" | "_signal" | "sys") {
                // These native initializers install tuple record classes,
                // including when imported without the os module.
                let _ = self.resolve("_osrecords", location, chain)?;
            }
        }
        Ok(Ok(self.origins[target].kind()))
    }
}
