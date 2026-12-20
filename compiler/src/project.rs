use anyhow::{Context, Result, bail, ensure};
use ruff_python_ast::{
    Expr, PythonVersion, Stmt, StmtImportFrom,
    visitor::{self, Visitor},
};
use ruff_python_parser::{Mode, ParseOptions, parse_unchecked};
use ruff_text_size::Ranged;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    path::{Path, PathBuf},
};

use pyaot_unicode::literals;
pub struct Source {
    original: Option<literals::Original>,
    pub file: String,
    pub chain: String,
    pub future_end: usize,
    pub module: String,
    pub package: bool,
    pub text: String,
    pub body: Vec<Stmt>,
    lines: Vec<usize>,
    comments: Vec<std::ops::Range<usize>>,
    lexical_warnings: Vec<(usize, String)>,
}
impl Source {
    fn original(&self, pos: usize) -> (&str, usize) {
        self.original
            .as_ref()
            .map_or((&self.text, pos), |m| (&m.text, m.offset(pos)))
    }
    pub fn spelling(&self, from: usize, to: usize) -> String {
        let (s, start) = self.original(from);
        pyaot_unicode::text::from_str(&s[start..self.original(to).1])
    }
    pub fn interpolation(&self, from: usize, after_expr: usize, end: usize, debug: bool) -> String {
        let mut part = from;
        let mut result = String::new();
        let start = self.comments.partition_point(|r| r.end <= from);
        // A '#' inside a string is significant. Drop only lexer-identified
        // comments, and stop before any nested format field.
        for chunk in self.comments[start..]
            .iter()
            .take_while(|r| r.start < end)
            .chain(std::iter::once(&(end..end)))
        {
            let upto = chunk.start;
            if after_expr < upto {
                let tail = after_expr.max(part);
                if let Some(i) = self.text[tail..upto]
                    .find(|c| matches!(c, '!' | ':' | '}') || !debug && c == '=')
                {
                    result.push_str(&self.spelling(part, tail + i));
                    break;
                }
            }
            result.push_str(&self.spelling(part, upto));
            part = chunk.end;
        }
        result
    }
    pub fn span(&self, node: &impl Ranged) -> [u32; 4] {
        let point = |offset| {
            let (_, byte) = self.original(offset);
            let line = self.lines.partition_point(|&s| s <= byte).max(1);
            (line as u32, (byte - self.lines[line - 1]) as u32)
        };
        let (start, col) = point(node.start().to_usize());
        let (end, end_col) = point(node.end().to_usize());
        [start, end, col, end_col]
    }
    pub fn loc(&self, offset: usize) -> (u32, usize) {
        let (text, offset) = self.original(offset);
        let pos = self.lines.partition_point(|&s| s <= offset).max(1);
        let col = text
            .get(self.lines[pos - 1]..offset)
            .unwrap_or_default()
            .chars()
            .count()
            + 1;
        (pos as u32, col)
    }
    fn parse(file: String, name: String, package: bool, text: &str) -> Result<Self> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text).to_owned();
        let lines = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(n, _)| n + 1))
            .collect();
        let mut src = Self {
            original: None,
            file,
            module: name,
            package,
            text,
            body: vec![],
            lines,
            comments: vec![],
            lexical_warnings: vec![],
            chain: String::new(),
            future_end: 0,
        };
        let options = || ParseOptions::from(Mode::Module).with_target_version(PythonVersion::PY315);
        let mut parsed = parse_unchecked(&src.text, options());
        let mut operator_source = None;
        if src.text.contains("barry_as_FLUFL")
            && parsed.syntax().as_module().is_some_and(|m| {
                m.body.iter().any(|s| {
                    matches!(s,Stmt::ImportFrom(f) if f.level==0
            &&f.module.as_ref().is_some_and(|m|m.as_str()=="__future__")
            &&f.names.iter().any(|a|a.name.as_str()=="barry_as_FLUFL"))
                })
            })
        {
            // Replace only adjacent operator tokens, never string literals or
            // comments. Both spellings occupy two ASCII bytes.
            use ruff_python_ast::token::TokenKind as K;
            let mut it = parsed.tokens().iter().peekable();
            while let Some(token) = it.next() {
                let offset = token.start().to_usize();
                if token.kind() == K::NotEqual && &src.text[token.range()] == "!=" {
                    let (l, c) = src.loc(offset);
                    bail!(
                        "{}:{l}:{c} [E100] with Barry as BDFL, use '<>' instead of '!='",
                        src.file
                    )
                }
                if token.kind() == K::Less
                    && it
                        .peek()
                        .is_some_and(|t| t.kind() == K::Greater && token.end() == t.start())
                {
                    operator_source.get_or_insert_with(|| src.text.clone());
                    src.text.replace_range(offset..offset + 2, "!=");
                    it.next();
                }
            }
            if operator_source.is_some() {
                parsed = parse_unchecked(&src.text, options())
            }
        }
        if let Some(index) =
            pyaot_unicode::indentation::Indentation::first_error(&src.text, parsed.tokens())
        {
            let (line, column) = src.loc(index);
            bail!(
                "{}:{line}:{column} [E100] {}",
                src.file,
                pyaot_unicode::indentation::TAB_ERROR
            )
        }
        src.lexical_warnings = literals::syntax_warnings(&src.text, parsed.tokens());
        src.original = literals::rewrite(&mut src.text, parsed.tokens());
        if src.original.is_some() {
            parsed = parse_unchecked(&src.text, options());
        }
        if let Some(e) = parsed
            .errors()
            .iter()
            .find(|e| !literals::class_keyword_error(&src.text, e.range(), &e.error))
        {
            let (offset, message) = crate::diagnostics::parse_site(&src.text, e, parsed.tokens());
            let (l, c) = src.loc(offset);
            bail!("{}:{l}:{c} [E100] {message}", src.file)
        }
        if let Some(e) = parsed.unsupported_syntax_errors().first() {
            if matches!(
                e.kind,
                ruff_python_parser::UnsupportedSyntaxErrorKind::ParenthesizedKeywordArgumentName
            ) && let Some(name) = parsed.tokens().iter().find(|t| {
                t.start() >= e.start()
                    && t.start() < e.end()
                    && t.kind() == ruff_python_ast::token::TokenKind::Identifier
            }) {
                let (l, c) = src.loc(name.start().to_usize());
                bail!(
                    "{}:{l}:{c} [E102] expression cannot contain assignment, perhaps you meant \"==\"?",
                    src.file
                )
            }
            let (l, c) = src.loc(e.start().to_usize());
            bail!("{}:{l}:{c} [E102] {e}", src.file)
        }
        if let Some(text) = operator_source {
            if let Some(original) = &mut src.original {
                original.text = text
            } else {
                src.original = Some(literals::Original::same_width(text))
            }
        }
        src.comments = parsed
            .tokens()
            .iter()
            .filter(|t| t.kind() == ruff_python_ast::token::TokenKind::Comment)
            .map(|t| t.start().to_usize()..t.end().to_usize())
            .collect();
        src.body = parsed
            .try_into_module()
            .context("expected a module")?
            .into_suite()
            .into_iter()
            .collect();
        for (i, s) in src.body.iter().enumerate() {
            if i == 0 && crate::sema::docstring(&src.body).is_some() {
                continue;
            }
            if matches!(s,Stmt::ImportFrom(f) if f.level==0&&f.module.as_ref().is_some_and(|m|m.as_str()=="__future__"))
            {
                src.future_end = s.end().to_usize();
            } else {
                break;
            }
        }
        checks::validate(&src)?;
        Ok(src)
    }
}

pub fn absolute_import(src: &Source, imp: &StmtImportFrom) -> Result<String> {
    let tail = imp.module.as_ref().map_or("", |n| n.as_str());
    if imp.level == 0 {
        return Ok(tail.to_owned());
    }
    let mut parts = src.module.split('.').collect::<Vec<_>>();
    if !src.package {
        parts.pop();
    }
    if (imp.level as usize) > parts.len() {
        bail!(
            "{}:{}:1 [E202] attempted relative import beyond top-level package",
            src.file,
            src.loc(imp.start().to_usize()).0
        )
    }
    parts.truncate(parts.len() + 1 - imp.level as usize);
    if !tail.is_empty() {
        parts.push(tail)
    }
    Ok(parts.join("."))
}
mod adapters;
mod archive;
mod checks;
#[cfg(test)]
mod declarations;
mod packages;
mod resolver;
mod wheel;
pub use adapters::Adapter;
pub use packages::{DependencyCheck, PackageOptions};
use resolver::{Origin, Resolver};

#[derive(Serialize, Clone)]
pub struct Input {
    pub module: String,
    pub path: String,
    pub sha256: String,
    pub kind: &'static str,
    pub package: bool,
    pub roots: Vec<usize>,
    pub import_chain: Vec<String>,
    pub encoding: &'static str,
}
#[derive(Serialize)]
pub struct Edge {
    importer: String,
    target: String,
    kind: &'static str,
    lazy: bool,
    resolution: &'static str,
    file: String,
    line: u32,
    column: usize,
}
#[derive(Default)]
pub struct Project {
    pub pyproject: Option<packages::ProjectFile>,
    pub script_metadata: Option<packages::ScriptMetadata>,
    pub entry_module: Option<String>,
    pub console_script: Option<wheel::ConsoleScript>,
    pub archives: archive::ArchiveInputs,
    pub distributions: Vec<packages::Selected>,
    pub dependency_check: Option<DependencyCheck>,
    pub entry_points: Vec<packages::EntryPoint>,
    pub adapters: Vec<adapters::Applied>,
    pub sources: Vec<Source>,
    pub inputs: Vec<Input>,
    pub edges: Vec<Edge>,
    pub warnings: BTreeSet<String>,
    pub native: BTreeSet<String>,
    pub protected: Vec<PathBuf>,
}
// Only recognize direct, unshadowed aliases of the bundled typing module.
// Invalidate aliases on rebinding and writes through module attributes.
// The branch itself is compiled, so an explicit --include is still effective.
struct SentinelWrite(bool);
impl<'a> Visitor<'a> for SentinelWrite {
    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Attribute(a) = expr
            && a.attr.as_str() == "TYPE_CHECKING"
            && a.ctx != ruff_python_ast::ExprContext::Load
        {
            self.0 = true;
        }
        visitor::walk_expr(self, expr);
    }
}
fn type_checking_guards(body: &[Stmt]) -> Vec<std::ops::Range<usize>> {
    let mut modules = BTreeSet::new();
    let mut flags = BTreeSet::new();
    let mut ranges = Vec::new();
    for stmt in body {
        if let Stmt::If(branch) = stmt {
            let guarded = match branch.test.as_ref() {
                Expr::Name(n) => flags.contains(n.id.as_str()),
                Expr::Attribute(a) if a.attr.as_str() == "TYPE_CHECKING" => {
                    matches!(a.value.as_ref(),Expr::Name(n) if modules.contains(n.id.as_str()))
                }
                _ => false,
            };
            if guarded && let (Some(first), Some(last)) = (branch.body.first(), branch.body.last())
            {
                ranges.push(first.start().to_usize()..last.end().to_usize());
            }
        }
        match stmt {
            Stmt::Import(i) => {
                for a in &i.names {
                    let name = a.asname.as_ref().map_or_else(
                        || a.name.as_str().split('.').next().unwrap(),
                        |s| s.as_str(),
                    );
                    flags.remove(name);
                    modules.remove(name);
                    if a.name.as_str() == "typing" {
                        modules.insert(name);
                    }
                }
            }
            Stmt::ImportFrom(i) => {
                for a in &i.names {
                    if a.name.as_str() == "*" {
                        modules.clear();
                        flags.clear();
                        continue;
                    }
                    let name = a
                        .asname
                        .as_ref()
                        .map_or_else(|| a.name.as_str(), |s| s.as_str());
                    flags.remove(name);
                    modules.remove(name);
                    if i.level == 0
                        && i.module.as_ref().is_some_and(|m| m.as_str() == "typing")
                        && a.name.as_str() == "TYPE_CHECKING"
                    {
                        flags.insert(name);
                    }
                }
            }
            _ if !modules.is_empty() || !flags.is_empty() => {
                let mut writes = crate::sema::Bindings::default();
                writes.visit_stmt(stmt);
                modules.retain(|name| !writes.binds(name));
                flags.retain(|name| !writes.binds(name));
                if !modules.is_empty() {
                    let mut fields = SentinelWrite(false);
                    fields.visit_stmt(stmt);
                    if fields.0 {
                        modules.clear();
                    }
                }
            }
            _ => {}
        }
    }
    ranges
}

struct Request {
    offset: usize,
    target: String,
    kind: &'static str,
    lazy: bool,
}
#[derive(Default)]
struct Imports<'s> {
    targets: Vec<Request>,
    relative: Vec<&'s StmtImportFrom>,
    dynamic: Vec<usize>,
}
impl<'a> Visitor<'a> for Imports<'a> {
    fn visit_stmt(&mut self, s: &'a Stmt) {
        match s {
            Stmt::Import(i) => {
                for alias in &i.names {
                    self.targets.push(Request {
                        offset: i.start().to_usize(),
                        target: alias.name.to_string(),
                        kind: "import",
                        lazy: i.is_lazy,
                    });
                }
            }
            Stmt::ImportFrom(i) => {
                if i.level == 0
                    && i.module.as_ref().is_some_and(|m| m.as_str() == "sys")
                    && i.names
                        .iter()
                        .any(|alias| matches!(alias.name.as_str(), "__excepthook__" | "excepthook"))
                {
                    self.targets.push(Request {
                        offset: i.start().to_usize(),
                        target: "traceback".into(),
                        kind: "protocol",
                        lazy: false,
                    });
                }
                self.relative.push(i);
            }
            Stmt::ClassDef(c) if c.type_params.is_some() => {
                self.targets.push(Request {
                    offset: c.start().to_usize(),
                    target: "typing".into(),
                    kind: "backend",
                    lazy: false,
                });
                visitor::walk_stmt(self, s);
            }
            Stmt::FunctionDef(f) if f.type_params.is_some() => {
                self.targets.push(Request {
                    offset: f.start().to_usize(),
                    target: "typing".into(),
                    kind: "backend",
                    lazy: true,
                });
                visitor::walk_stmt(self, s);
            }
            Stmt::TypeAlias(t) => {
                self.targets.push(Request {
                    offset: t.start().to_usize(),
                    target: "typing".into(),
                    kind: "backend",
                    lazy: true,
                });
                visitor::walk_stmt(self, s);
            }
            _ => visitor::walk_stmt(self, s),
        }
    }
    fn visit_expr(&mut self, e: &'a Expr) {
        if matches!(e,Expr::Name(n) if n.id.as_str()=="breakpoint")
            || matches!(e,Expr::Attribute(a) if matches!(a.attr.as_str(),"breakpoint"|"breakpointhook"|"__breakpointhook__"))
        {
            self.targets.push(Request {
                offset: e.start().to_usize(),
                target: "pdb".into(),
                kind: "protocol",
                lazy: true,
            });
        }
        if let Expr::Attribute(attr) = e
            && attr.attr.as_str() == "get_resource_reader"
        {
            self.targets.push(Request {
                offset: e.start().to_usize(),
                target: "importlib.resources._common".into(),
                kind: "protocol",
                lazy: true,
            });
        }
        // Non-native text codecs are ordinary bundled code. Constant encodings
        // on the native fast path need no extra imports in the linked program.
        if let Expr::Call(call) = e {
            let positional = match &*call.func {
                Expr::Attribute(a) if matches!(a.attr.as_str(), "encode" | "decode") => Some(0),
                Expr::Name(n) if matches!(n.id.as_str(), "str" | "bytes" | "bytearray") => Some(1),
                Expr::Name(n) if n.id.as_str() == "open" => Some(3),
                _ => None,
            };
            if let Some(i) = positional
                && let Some(label) = call.arguments.args.get(i).or_else(|| {
                    call.arguments
                        .keywords
                        .iter()
                        .find(|k| k.arg.as_ref().is_some_and(|a| a.as_str() == "encoding"))
                        .map(|k| &k.value)
                })
                && match label {
                    Expr::StringLiteral(l) => matches!(
                        l.value
                            .to_str()
                            .to_ascii_lowercase()
                            .replace('_', "-")
                            .as_str(),
                        "idna"
                            | "charmap"
                            | "undefined"
                            | "base64"
                            | "base64-codec"
                            | "hex"
                            | "hex-codec"
                            | "quopri"
                            | "quopri-codec"
                            | "rot13"
                            | "rot-13"
                            | "uu"
                            | "uu-codec"
                            | "zlib"
                            | "zlib-codec"
                            | "bz2"
                            | "bz2-codec"
                    ),
                    Expr::NoneLiteral(_) => false,
                    _ => true,
                }
            {
                self.targets.push(Request {
                    offset: e.start().to_usize(),
                    target: "_codecs".into(),
                    kind: "protocol",
                    lazy: false,
                });
            }
        }
        if let Expr::Attribute(a) = e
            && matches!(a.attr.as_str(), "__excepthook__" | "excepthook")
        {
            self.targets.push(Request {
                offset: e.start().to_usize(),
                target: "traceback".into(),
                kind: "protocol",
                lazy: false,
            });
        }
        if let Expr::Attribute(a) = e
            && matches!(a.attr.as_str(), "__reduce_ex__" | "__reduce__")
        {
            self.targets.push(Request {
                offset: e.start().to_usize(),
                target: "copyreg".into(),
                kind: "protocol",
                lazy: false,
            });
        }
        if let Expr::Call(c) = e {
            let name = match &*c.func {
                Expr::Name(n) => n.id.as_str(),
                Expr::Attribute(a) if a.attr.as_str() != "__import__" => a.attr.as_str(),
                _ => "",
            };
            if matches!(name, "run_module" | "run_path") {
                let offset = c.start().to_usize();
                let keyword = if name == "run_module" {
                    "mod_name"
                } else {
                    "path_name"
                };
                let arg = c.arguments.args.first().or_else(|| {
                    c.arguments
                        .keywords
                        .iter()
                        .find(|k| k.arg.as_ref().is_some_and(|a| a.as_str() == keyword))
                        .map(|k| &k.value)
                });
                if let Some(Expr::StringLiteral(s)) = arg {
                    let value = s.value.to_str();
                    if name == "run_module" {
                        self.targets.push(Request {
                            offset,
                            target: value.into(),
                            kind: "literal",
                            lazy: false,
                        });
                        self.targets.push(Request {
                            offset,
                            target: format!("{value}.__main__"),
                            kind: "member",
                            lazy: false,
                        });
                    } else if !value.starts_with('/') && !value.split('/').any(|s| s == "..") {
                        let path = value.strip_suffix(".py").unwrap_or(value);
                        let mut parts = path
                            .split('/')
                            .filter(|s| !s.is_empty() && *s != ".")
                            .collect::<Vec<_>>();
                        if !value.ends_with(".py") {
                            parts.push("__main__")
                        }
                        self.targets.push(Request {
                            offset,
                            target: parts.join("."),
                            kind: "literal",
                            lazy: false,
                        });
                    } else {
                        self.dynamic.push(offset)
                    }
                } else {
                    self.dynamic.push(offset)
                }
            }
        }
        if let Expr::Call(c) = e
            && (matches!(&*c.func,Expr::Name(n) if n.id.as_str()=="__import__"||n.id.as_str()=="import_module")
                || matches!(&*c.func,Expr::Attribute(a) if a.attr.as_str()=="import_module"))
        {
            let offset = c.start().to_usize();
            if let Some(Expr::StringLiteral(s)) = c.arguments.args.first() {
                let mut target = s.value.to_str().to_string();
                if target.starts_with('.') {
                    let package = c.arguments.args.get(1).or_else(|| {
                        c.arguments
                            .keywords
                            .iter()
                            .find(|k| k.arg.as_ref().is_some_and(|a| a.as_str() == "package"))
                            .map(|k| &k.value)
                    });
                    if let Some(Expr::StringLiteral(p)) = package
                        && let Some(value) = relative_literal(&target, p.value.to_str())
                    {
                        target = value;
                    } else {
                        self.dynamic.push(offset);
                        visitor::walk_expr(self, e);
                        return;
                    }
                }
                self.targets.push(Request {
                    offset,
                    target,
                    kind: "literal",
                    lazy: false,
                });
            } else {
                self.dynamic.push(offset);
            }
        }
        visitor::walk_expr(self, e);
    }
}
fn relative_literal(name: &str, package: &str) -> Option<String> {
    let tail = name.trim_start_matches('.');
    let level = name.len() - tail.len();
    let mut parts = package.split('.').collect::<Vec<_>>();
    if level > parts.len() {
        return None;
    }
    parts.truncate(parts.len() + 1 - level);
    if !tail.is_empty() {
        parts.push(tail)
    }
    Some(parts.join("."))
}
pub fn sha(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub struct Entry {
    pub root: PathBuf,
    pub kind: EntryKind,
}
pub enum EntryKind {
    Script(PathBuf),
    Application(PathBuf),
    Module(String),
    Console(String),
}
impl Entry {
    pub fn path(path: &Path) -> Result<Self> {
        let file = path
            .canonicalize()
            .with_context(|| format!("[E200] cannot open {}", path.display()))?;
        if file.is_dir() {
            return Ok(Self {
                root: file.clone(),
                kind: EntryKind::Application(file),
            });
        }
        ensure!(
            file.is_file(),
            "[E200] expected a script or an application: {}",
            file.display()
        );
        let root = file
            .parent()
            .context("[E200] missing source directory")?
            .to_owned();
        let archive = file
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip") || ext.eq_ignore_ascii_case("pyz"));
        let kind = if archive {
            EntryKind::Application(file)
        } else {
            EntryKind::Script(file)
        };
        Ok(Self { root, kind })
    }
    pub fn console(name: &str) -> Result<Self> {
        ensure!(
            wheel::valid_name(name),
            "[E210] invalid console script name '{name}'"
        );
        Ok(Self {
            root: std::env::current_dir()?.canonicalize()?,
            kind: EntryKind::Console(name.to_owned()),
        })
    }
    pub fn module(name: &str) -> Result<Self> {
        ensure!(
            !name.starts_with('-')
                && name.split('.').next() != Some("__main__")
                && name
                    .split('.')
                    .all(|part| !part.is_empty() && !part.contains(['/', '\\', '\0'])),
            "[E208] invalid module entry '{name}'"
        );
        Ok(Self {
            root: std::env::current_dir()?.canonicalize()?,
            kind: EntryKind::Module(name.to_owned()),
        })
    }
}
pub fn discover(
    entry: &Entry,
    roots: &[PathBuf],
    included: &[String],
    adapters: &[Adapter],
    packages: &PackageOptions,
    target: &str,
) -> Result<Project> {
    let project_root = packages.project_root()?;
    let search = project_root
        .iter()
        .chain(roots)
        .cloned()
        .collect::<Vec<_>>();
    let mut resolver = Resolver::new(entry, &search)?;
    let mut project = Project::default();
    if matches!(entry.kind, EntryKind::Application(_)) {
        let _ = resolver.resolve("sys", "<entry>:1:1", &["__main__".to_owned()])?;
        project.entry_module = Some("__main__".to_owned());
    }
    // Dependency checks and lowering must use exactly the same entry bytes.
    let mut script = if packages.script_metadata {
        ensure!(
            matches!(entry.kind, EntryKind::Script(_)),
            "[E215] --script-metadata expects a single source file entry"
        );
        let source = resolver.decoded("__main__", &resolver.origins["__main__"])?;
        project.script_metadata =
            Some(packages::ScriptMetadata::parse(&source.file, &source.text)?);
        Some(source)
    } else {
        None
    };
    packages.collect(
        &mut resolver,
        &mut project,
        entry,
        target,
        project_root.as_deref(),
    )?;
    if let EntryKind::Module(requested) = &entry.kind {
        let target = resolver.resolve_entry(requested)?;
        let resolution = resolver.origins[&target].kind();
        project.edges.push(Edge {
            importer: "__main__".into(),
            target: target.clone(),
            kind: "entry",
            lazy: false,
            resolution,
            file: "<entry>".into(),
            line: 1,
            column: 1,
        });
        project.entry_module = Some(target);
    }
    while let Some((name, mut chain)) = resolver.queue.pop_front() {
        chain.push(name.clone());
        let origin = resolver.origins[&name].clone();
        let resolver::Decoded {
            file,
            digest,
            mut text,
            encoding,
        } = if name == "__main__"
            && let Some(source) = script.take()
        {
            source
        } else {
            resolver.decoded(&name, &origin)?
        };
        if let Some((adapter, recipe)) = adapters.iter().find_map(|adapter| {
            adapter
                .recipes()
                .iter()
                .find(|recipe| recipe.module == name)
                .map(|r| (*adapter, r))
        }) {
            ensure!(
                matches!(origin, Origin::File { .. }),
                "[E207] {name} adapter requires a source file"
            );
            let (changed, record) = recipe.apply(adapter, &file, &digest, &text)?;
            project.adapters.push(record);
            text = changed;
        }
        let mut source = Source::parse(file, name.clone(), origin.package(), &text)
            .with_context(|| format!("import chain {}", chain.join(" -> ")))?;
        source.chain = format!("import chain {}", chain.join(" -> "));
        let mut imports = Imports::default();
        imports.visit_body(&source.body);
        let guards = type_checking_guards(&source.body);
        for off in imports.dynamic {
            let (line, column) = source.loc(off);
            project.warnings.insert(format!("{}:{line}:{column} [W202] dynamic module name; add --include for each selectable module",source.file));
            project.edges.push(Edge {
                importer: name.clone(),
                target: String::new(),
                kind: "dynamic",
                lazy: false,
                resolution: "runtime",
                file: source.file.clone(),
                line,
                column,
            });
        }
        for imp in imports.relative {
            let module = absolute_import(&source, imp)?;
            let offset = imp.start().to_usize();
            imports.targets.push(Request {
                offset,
                target: module.clone(),
                kind: "from",
                lazy: imp.is_lazy,
            });
            for alias in &imp.names {
                if alias.name.as_str() != "*" {
                    imports.targets.push(Request {
                        offset,
                        target: format!("{module}.{}", alias.name),
                        kind: "member",
                        lazy: imp.is_lazy,
                    });
                }
            }
        }
        // Pickles produced by Python 3.13 refer to this compatibility module.
        // Link its initializer without importing it eagerly.
        if name == "pathlib" && matches!(origin, Origin::Bundled { .. }) {
            imports.targets.push(Request {
                offset: 0,
                target: "pathlib._local".into(),
                kind: "registry",
                lazy: true,
            });
        }
        // dbm.open probes backends by name and keeps the first available one.
        if name == "dbm" && matches!(origin, Origin::Bundled { .. }) {
            for backend in ["dbm.sqlite3", "dbm.dumb"] {
                imports.targets.push(Request {
                    offset: 0,
                    target: backend.into(),
                    kind: "backend",
                    lazy: false,
                });
            }
        }
        // These modules are selected by name in encodings.search_function.
        // Their class-based stream adapters are part of the static import graph.
        if name == "encodings" && matches!(origin, Origin::Bundled { .. }) {
            for codec in "ascii base64_codec big5 big5hkscs bz2_codec charmap cp037 cp1006 cp1026 cp1125 cp1140 cp1250 cp1251 cp1252 cp1253 cp1254 cp1255 cp1256 cp1257 cp1258 cp273 cp424 cp437 cp500 cp720 cp737 cp775 cp850 cp852 cp855 cp856 cp857 cp858 cp860 cp861 cp862 cp863 cp864 cp865 cp866 cp869 cp874 cp875 cp932 cp949 cp950 euc_jis_2004 euc_jisx0213 euc_jp euc_kr gb18030 gb2312 gbk hex_codec hp_roman8 hz idna iso2022_jp iso2022_jp_1 iso2022_jp_2 iso2022_jp_2004 iso2022_jp_3 iso2022_jp_ext iso2022_kr iso8859_1 iso8859_10 iso8859_11 iso8859_13 iso8859_14 iso8859_15 iso8859_16 iso8859_2 iso8859_3 iso8859_4 iso8859_5 iso8859_6 iso8859_7 iso8859_8 iso8859_9 johab koi8_r koi8_t koi8_u kz1048 latin_1 mac_arabic mac_croatian mac_cyrillic mac_farsi mac_greek mac_iceland mac_latin2 mac_roman mac_romanian mac_turkish mbcs oem palmos ptcp154 punycode quopri_codec raw_unicode_escape rot_13 shift_jis shift_jis_2004 shift_jisx0213 tis_620 undefined unicode_escape utf_16 utf_16_be utf_16_le utf_32 utf_32_be utf_32_le utf_7 utf_8 utf_8_sig uu_codec zlib_codec".split_whitespace(){
                imports.targets.push(Request{offset:0,target:format!("encodings.{codec}"),kind:"registry",lazy:false});
            }
        }
        // The standard DOM registry chooses its built-in implementation
        // from a string. Keep that module available without initializing it.
        if name == "xml.dom.domreg" && matches!(origin, Origin::Bundled { .. }) {
            imports.targets.push(Request {
                offset: 0,
                target: "xml.dom.minidom".into(),
                kind: "registry",
                lazy: false,
            });
        }
        imports.targets.sort_by_key(|r| r.offset);
        if name == project.entry_module.as_deref().unwrap_or("__main__") {
            for n in included {
                imports.targets.push(Request {
                    offset: 0,
                    target: n.clone(),
                    kind: "declared",
                    lazy: false,
                })
            }
        }
        for Request {
            offset,
            target,
            kind,
            lazy,
        } in imports.targets
        {
            let (line, column) = source.loc(offset);
            let location = format!("{}:{line}:{column}", source.file);
            if target
                .split('.')
                .any(|s| s.is_empty() || s.contains(['/', '\\', '\0']))
            {
                if included.contains(&target) {
                    bail!("{location} [E201] invalid module name: {target}")
                }
                continue;
            }
            if kind != "declared"
                && guards.iter().any(|range| range.contains(&offset))
                && matches!(resolver.origins.get("typing"), Some(Origin::Bundled { .. }))
            {
                project.edges.push(Edge {
                    importer: name.clone(),
                    target,
                    kind,
                    lazy,
                    resolution: "type-only",
                    file: source.file.clone(),
                    line,
                    column,
                });
                continue;
            }
            let resolved = resolver
                .resolve(&target, &location, &chain)
                .with_context(|| format!("import chain {}", chain.join(" -> ")))?;
            let resolution = match resolved {
                Ok(success) => success,
                Err(missing) if included.contains(&target) => {
                    bail!("{location} [E201] required module '{missing}' was not found")
                }
                Err(missing) if kind == "member" && missing == target => "attribute",
                Err(missing) => {
                    project.warnings.insert(format!("{location} [W201] '{missing}' is absent; importing it will raise ModuleNotFoundError"));
                    "missing"
                }
            };
            project.edges.push(Edge {
                importer: name.clone(),
                target,
                kind,
                lazy,
                resolution,
                file: source.file.clone(),
                line,
                column,
            });
        }
        if let Origin::File { file, root, .. } = &origin
            && !resolver.archives.contains_key(root)
        {
            project.protected.push(file.clone())
        }
        project.inputs.push(Input {
            module: name,
            path: source.file.clone(),
            sha256: digest,
            kind: origin.kind(),
            package: origin.package(),
            roots: origin.roots(),
            import_chain: chain,
            encoding,
        });
        for (at, message) in std::mem::take(&mut source.lexical_warnings) {
            let (line, column) = source.loc(at);
            project
                .warnings
                .insert(format!("{}:{line}:{column} [W101] {message}", source.file));
        }
        project.sources.push(source);
    }
    for adapter in adapters {
        ensure!(
            project.adapters.iter().any(|a| a.name == *adapter),
            "[E207] requested adapter did not match a reachable module: {}",
            adapter
                .recipes()
                .iter()
                .map(|r| r.module)
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    for (root, archive) in resolver.archives {
        archive.collect(root, &mut project)?;
    }
    for (name, origin) in resolver.origins {
        if matches!(origin, Origin::Native) {
            project.native.insert(name);
        }
    }
    Ok(project)
}

// Scan an ASCII-compatible coding cookie before interpreting any source text.
fn decode(file: &str, bytes: &[u8]) -> Result<(String, &'static str)> {
    let bom = bytes.starts_with(b"\xef\xbb\xbf");
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let mut declared = None;
    for line in bytes.split(|&b| b == b'\n').take(2) {
        let line = String::from_utf8_lossy(line);
        let text = line.trim_start_matches([' ', '\t', '\r', '\u{c}']);
        if text.is_empty() {
            continue;
        }
        if !text.starts_with('#') {
            break;
        }
        if let Some((_, suffix)) = text.split_once("coding")
            && let Some(name) = suffix.strip_prefix([':', '='])
        {
            let name = name
                .trim_start()
                .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_' | '.'))
                .next()
                .unwrap_or_default();
            if !name.is_empty() {
                declared = Some(name.to_ascii_lowercase().replace('_', "-"));
                break;
            }
        }
    }
    let kind = declared.as_deref().unwrap_or("utf-8");
    let encoding = match kind {
        "utf-8" | "utf8" | "utf-8-sig" | "utf8-sig" => "utf-8",
        "ascii" | "us-ascii" => "ascii",
        "latin-1" | "latin1" | "iso8859-1" | "iso-8859-1" | "l1" => "latin-1",
        _ => pyaot_unicode::legacy::lookup(&kind.replace('-', ""))
            .with_context(|| format!("{file}:1:1 [E103] unsupported source encoding {kind}"))?,
    };
    ensure!(
        !bom || encoding == "utf-8",
        "{file}:1:1 [E103] UTF-8 BOM conflicts with {encoding}"
    );
    let text = if encoding == "latin-1" {
        bytes.iter().map(|&b| char::from(b)).collect()
    } else if encoding != "utf-8" && encoding != "ascii" {
        pyaot_unicode::legacy::source(encoding, bytes).map_err(|at| {
            anyhow::anyhow!("{file}:1:1 [E103] invalid {encoding} sequence at byte {at}")
        })?
    } else {
        if encoding == "ascii" {
            ensure!(
                bytes.is_ascii(),
                "{file}:1:1 [E103] expected ASCII Python source"
            )
        }
        std::str::from_utf8(bytes)
            .with_context(|| format!("{file}:1:1 [E103] expected UTF-8 Python source"))?
            .to_owned()
    };
    ensure!(
        !text.contains('\0'),
        "{file}:1:1 [E100] source code cannot contain null bytes"
    );
    Ok((text.replace("\r\n", "\n").replace('\r', "\n"), encoding))
}

/// Resource paths form a separate namespace. They never extend the set of
/// importable modules or cause the loader to evaluate source from a resource.
pub fn resources(
    dir: &Path,
    names: &[String],
    embedded: std::collections::BTreeMap<String, Vec<u8>>,
    program: &mut pyaot_abi::Program,
) -> Result<Vec<serde_json::Value>> {
    let mut report = vec![];
    for (logical, data) in embedded {
        register(&logical, data, program, &mut report)?;
    }
    for item in names {
        let (logical, path) = item.split_once('=').unwrap_or((item, item));
        let p = dir.join(path);
        ensure!(p.is_file(), "[E205] missing resource: {}", p.display());
        let data = fs::read(&p).with_context(|| format!("[E205] read {}", p.display()))?;
        register(logical, data, program, &mut report)?;
    }
    Ok(report)
}
fn register(
    logical: &str,
    data: Vec<u8>,
    program: &mut pyaot_abi::Program,
    report: &mut Vec<serde_json::Value>,
) -> Result<()> {
    let name = Path::new(logical);
    ensure!(
        !logical.is_empty()
            && name
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
            && name.components().collect::<PathBuf>().to_string_lossy() == logical,
        "[E205] resource must have a normalized relative name: {logical}"
    );
    ensure!(
        name.extension()
            .is_none_or(|s| !matches!(s.to_str(), Some("py" | "pyc" | "so" | "pyd"))),
        "[E205] code cannot be registered as a data resource: {logical}"
    );
    ensure!(
        !program.resources.contains_key(logical),
        "[E205] duplicate resource: {logical}"
    );
    let prefix = format!("{logical}/");
    ensure!(
        !name.ancestors().skip(1).any(|part| part
            .to_str()
            .is_some_and(|key| program.resources.contains_key(key)))
            && !program
                .resources
                .range(prefix.clone()..)
                .next()
                .is_some_and(|(key, _)| key.starts_with(&prefix)),
        "[E205] conflicting resource file and directory: {logical}"
    );
    report.push(serde_json::json!({"name":logical,"sha256":sha(&data),"size":data.len()}));
    program.resources.insert(logical.into(), data);
    Ok(())
}
