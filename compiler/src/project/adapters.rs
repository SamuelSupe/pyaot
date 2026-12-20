//! Opt-in ports pinned to individual upstream files. Only modules selected
//! by normal import resolution are transformed, including inside archives.
use super::sha;
use anyhow::{Result, ensure};
use serde::Serialize;

#[derive(Clone, Copy, Eq, PartialEq, Debug, clap::ValueEnum, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Adapter {
    Six,
    Attrs,
    TypingExtensions,
    Pygments,
}

pub struct Recipe {
    pub module: &'static str,
    pub version: &'static str,
    pub source_sha256: &'static str,
    edits: &'static [Edit],
}

#[derive(Serialize)]
pub struct Applied {
    pub name: Adapter,
    version: &'static str,
    module: &'static str,
    source_sha256: String,
    adapted_sha256: String,
}

impl Adapter {
    pub fn recipes(self) -> &'static [Recipe] {
        match self {
            Self::Six => &[Recipe {
                module: "six",
                version: "1.17.0",
                source_sha256: "c51c91f703d3d4b3696c923cb5fec213e05e75d9215393befac7f2fa6a3904df",
                edits: SIX,
            }],
            Self::Attrs => &[Recipe {
                module: "attr._make",
                version: "25.4.0",
                source_sha256: "351243192f2cca0da1dd835f9553682b61704770a9752671c7c33a95a7309630",
                edits: ATTRS,
            }],
            Self::TypingExtensions => &[Recipe {
                module: "typing_extensions",
                version: "4.15.0",
                source_sha256: "433d11d170d3a24d2eb065ebc1bfe848cea7e3d7ce68567ab52bea2d4c2f7ed8",
                edits: TYPING_EXTENSIONS,
            }],
            Self::Pygments => &[
                Recipe {
                    module: "pygments.lexers",
                    version: "2.19.2",
                    source_sha256: "e98873c462a55a4dfc3fa269209510d6b56f5740c4663126758b1d310e7c8529",
                    edits: LEXERS,
                },
                Recipe {
                    module: "pygments.formatters",
                    version: "2.19.2",
                    source_sha256: "ecebaf9a860bca83f3a0e415fdbac71bc19229807fc2315290042783ac76cbd8",
                    edits: FORMATTERS,
                },
            ],
        }
    }
}

impl Recipe {
    pub fn covers(&self, line: u32) -> bool {
        self.edits
            .iter()
            .any(|edit| (edit.0..=edit.1).contains(&(line as usize)))
    }
    pub fn apply(
        &self,
        name: Adapter,
        file: &str,
        digest: &str,
        text: &str,
    ) -> Result<(String, Applied)> {
        let Recipe {
            version,
            module,
            source_sha256: expected,
            edits,
        } = *self;
        ensure!(
            digest == expected,
            "{file}:1:1 [E207] {module} adapter requires the exact {version} source (expected {expected}, found {digest})"
        );
        let mut lines: Vec<_> = text.split_inclusive('\n').collect();
        for &Edit(start, end, anchor, replacement) in edits {
            let Some(span) = lines.get_mut(start - 1..end) else {
                anyhow::bail!("{file}:{start}:1 [E207] invalid built-in adapter range")
            };
            ensure!(
                span[0].trim_start().starts_with(anchor)
                    && replacement.lines().count() <= span.len(),
                "{file}:{start}:1 [E207] inconsistent built-in adapter for {module}"
            );
            span.fill("\n");
            for (line, part) in span.iter_mut().zip(replacement.split_inclusive('\n')) {
                *line = part;
            }
        }
        let adapted = lines.concat();
        let applied = Applied {
            name,
            version,
            module,
            source_sha256: digest.to_owned(),
            adapted_sha256: sha(adapted.as_bytes()),
        };
        Ok((adapted, applied))
    }
}

// One-based inclusive spans on the pinned files. Retain each original
// newline so statements outside the replacements keep their locations.
struct Edit(usize, usize, &'static str, &'static str);

// Both aliases are already provided by the selected 3.15 standard library.
// The older backports evaluate strings in a caller-supplied namespace.
const TYPING_EXTENSIONS: &[Edit] = &[
    Edit(
        3896,
        4036,
        "if sys.version_info >= (3, 14):",
        "from annotationlib import Format, get_annotations\n",
    ),
    Edit(
        4039,
        4207,
        "if hasattr(typing, \"evaluate_forward_ref\"):",
        "evaluate_forward_ref = typing.evaluate_forward_ref\n",
    ),
];

// Keep normal named lookup and entry-point discovery. File-based loaders
// would otherwise execute arbitrary source supplied after the build.
const LEXERS: &[Edit] = &[Edit(
    135,
    166,
    "def load_lexer_from_file(",
    r#"def load_lexer_from_file(filename, lexername="CustomLexer", **options):
    """Loading Python source at runtime is unavailable in a native build."""
    raise ClassNotFound("PyAOT cannot execute a lexer file. Include the lexer as a pygments.lexers entry point at build time.")
"#,
)];
const FORMATTERS: &[Edit] = &[Edit(
    84,
    115,
    "def load_formatter_from_file(",
    r#"def load_formatter_from_file(filename, formattername="CustomFormatter", **options):
    """Loading Python source at runtime is unavailable in a native build."""
    raise ClassNotFound("PyAOT cannot execute a formatter file. Include the formatter as a pygments.formatters entry point at build time.")
"#,
)];

const SIX: &[Edit] = &[Edit(
    729,
    759,
    "else:",
    r#"def raise_from(value, from_value):
    try:
        raise value from from_value
    finally:
        value = None
"#,
)];

const ATTRS: &[Edit] = &[
    Edit(216, 264, "def _compile_and_eval(", ""),
    Edit(499, 550, "def _make_cached_property_getattr(", ""),
    Edit(660, 660, "\"_script_snippets\"", ""),
    Edit(752, 755, "# tuples of script", ""),
    Edit(770, 787, "def _eval_snippets(", ""),
    Edit(794, 794, "self._eval_snippets()", ""),
    Edit(
        992,
        1001,
        "def add_repr(",
        r#"    def add_repr(self, ns):
        self._cls_dict["__repr__"] = self._add_method_dunders(_repr_for(self._attrs, ns))
        self._repr_added = True
        return self
"#,
    ),
    Edit(
        1058,
        1072,
        "def add_hash(",
        r#"    def add_hash(self):
        fn = _hash_for(self._cls, self._attrs, self._cache_hash)
        self._cls_dict["__hash__"] = self._add_method_dunders(fn)
        return self
"#,
    ),
    Edit(
        1073,
        1097,
        "def add_init(",
        r#"    def add_init(self):
        self._cls_dict["__init__"] = self._add_method_dunders(_init_for(self, "__init__"))
        return self
"#,
    ),
    Edit(
        1111,
        1135,
        "def add_attrs_init(",
        r#"    def add_attrs_init(self):
        self._cls_dict["__attrs_init__"] = self._add_method_dunders(_init_for(self, "__attrs_init__"))
        return self
"#,
    ),
    Edit(
        1136,
        1149,
        "def add_eq(",
        r#"    def add_eq(self):
        self._cls_dict["__eq__"] = self._add_method_dunders(_eq_for(self._attrs))
        self._cls_dict["__ne__"] = __ne__
        return self
"#,
    ),
    Edit(1605, 1690, "def _make_hash_script(", ""),
    Edit(1703, 1739, "def _make_eq_script(", ""),
    Edit(1796, 1884, "def _add_eq(", ""),
    Edit(
        1986,
        2406,
        "def _make_init_script(",
        include_str!("../../adapters/attrs-25.4.0.py"),
    ),
];
