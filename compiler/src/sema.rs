use anyhow::{Result, bail};
use pyaot_abi::{Code, Scope, Signature};
use ruff_python_ast::{
    self as ast, ExceptHandler, Expr, ExprContext, Parameters, Pattern, Stmt,
    visitor::{self, Visitor},
};
use ruff_text_size::Ranged;
use std::collections::{BTreeSet, HashSet};

#[derive(Default)]
pub struct Bindings {
    names: BTreeSet<String>,
    imports: HashSet<String>,
    globals: BTreeSet<String>,
    nonlocals: BTreeSet<String>,
    generator: bool,
    private: String,
    nested: bool,
    declarations: Vec<(String, usize)>,
    reads: HashSet<String>,
    annotations: HashSet<String>,
    conflict: Option<DeclarationConflict>,
}

struct DeclarationConflict {
    offset: usize,
    name: String,
    scope: &'static str,
    action: Action,
}

enum Action {
    Read,
    Assign,
    Annotate,
}

pub fn signature(params: Option<&Parameters>) -> Result<Signature> {
    let Some(p) = params else {
        return Ok(Signature::default());
    };
    let sig = Signature {
        positional: p
            .posonlyargs
            .iter()
            .chain(&p.args)
            .map(|v| v.name().to_string())
            .collect(),
        pos_only: p.posonlyargs.len(),
        keyword_only: p.kwonlyargs.iter().map(|v| v.name().to_string()).collect(),
        vararg: p.vararg.as_ref().map(|v| v.name.to_string()),
        kwarg: p.kwarg.as_ref().map(|v| v.name.to_string()),
    };
    let mut seen = HashSet::new();
    for name in sig.parameters() {
        if !seen.insert(name) {
            bail!("duplicate argument '{name}' in function definition")
        }
    }
    Ok(sig)
}
impl Bindings {
    pub fn binds(&self, name: &str) -> bool {
        self.names.contains(name) || self.imports.contains(name)
    }
    fn key(&self, name: &str) -> String {
        pyaot_abi::mangle(&self.private, name).into_owned()
    }
    fn bind(&mut self, name: &str) {
        self.names.insert(self.key(name));
    }
    fn declare(&mut self, names: &[ast::Identifier], offset: usize, global: bool) {
        let scope = if global { "global" } else { "nonlocal" };
        for name in names {
            let key = self.key(name);
            // An import creates a binding, but Python permits the declaration
            // after an import. Repeated declarations must check intervening uses.
            let action = if self.reads.contains(&key) {
                Some(Action::Read)
            } else if self.annotations.contains(&key) {
                Some(Action::Annotate)
            } else if self.names.contains(&key) {
                Some(Action::Assign)
            } else {
                None
            };
            if let Some(action) = action {
                self.conflict.get_or_insert_with(|| DeclarationConflict {
                    offset,
                    name: name.to_string(),
                    scope,
                    action,
                });
            }
            let declared = if global {
                &mut self.globals
            } else {
                &mut self.nonlocals
            };
            if declared.insert(key.clone()) {
                self.declarations.push((key, offset));
            }
        }
    }
    fn annotate(&mut self, name: &str, offset: usize) {
        let key = self.key(name);
        if self.nested && (self.globals.contains(&key) || self.nonlocals.contains(&key)) {
            self.conflict.get_or_insert_with(|| DeclarationConflict {
                offset,
                name: name.to_owned(),
                scope: if self.globals.contains(&key) {
                    "global"
                } else {
                    "nonlocal"
                },
                action: Action::Annotate,
            });
        }
        self.annotations.insert(key);
    }
    pub(crate) fn generator_body(body: &[Stmt]) -> bool {
        let mut bindings = Self::default();
        bindings.visit_body(body);
        bindings.generator
    }
    pub fn for_code(code: &Code, private: &str) -> Self {
        let mut bindings = Self {
            private: if code.scope == Scope::Class {
                code.name.clone()
            } else {
                private.to_owned()
            },
            nested: true,
            ..Self::default()
        };
        for name in code.signature.parameters() {
            bindings.bind(name);
        }
        bindings
    }
    pub fn reject_type_nonlocals(
        &self,
        parameters: &BTreeSet<String>,
        src: &crate::project::Source,
    ) -> Result<()> {
        if let Some((name, offset)) = self
            .declarations
            .iter()
            .find(|(name, _)| self.nonlocals.contains(name) && parameters.contains(name))
        {
            let (line, col) = src.loc(*offset);
            bail!(
                "{}:{line}:{col} [E101] nonlocal binding not allowed for type parameter '{name}'",
                src.file
            )
        }
        Ok(())
    }
    pub fn apply(
        mut self,
        code: &mut Code,
        outer: &BTreeSet<String>,
        src: &crate::project::Source,
    ) -> Result<()> {
        let at = |off| {
            let (l, c) = src.loc(off);
            format!("{}:{l}:{c} [E101]", src.file)
        };
        if let Some(DeclarationConflict {
            offset,
            name,
            scope,
            action,
        }) = &self.conflict
        {
            let site = at(*offset);
            let key = self.key(name);
            if code.signature.parameters().any(|arg| arg == &key) {
                bail!("{site} name '{name}' is parameter and {scope}");
            }
            let action = match action {
                Action::Read => "used prior to",
                Action::Assign => "assigned to before",
                Action::Annotate => bail!("{site} annotated name '{name}' can't be {scope}"),
            };
            bail!("{site} name '{name}' is {action} {scope} declaration");
        }
        for (n, offset) in &self.declarations {
            if !self.nonlocals.contains(n) {
                continue;
            }
            let site = at(*offset);
            if self.globals.contains(n) {
                bail!("{site} name '{n}' is nonlocal and global")
            }
            if code.scope == Scope::Module {
                bail!("{site} nonlocal declaration not allowed at module level")
            }
            if !outer.contains(n) {
                bail!("{site} no binding for nonlocal '{n}' found")
            }
        }
        self.names.extend(self.imports);
        self.names
            .retain(|s| !self.globals.contains(s) && !self.nonlocals.contains(s));
        code.locals = self.names.into_iter().collect();
        code.globals = self.globals.into_iter().collect();
        code.nonlocals = self.nonlocals.into_iter().collect();
        code.generator |= self.generator;
        Ok(())
    }
    fn visit_outer_parameters(&mut self, p: &Parameters) {
        for arg in p.iter_non_variadic_params() {
            if let Some(e) = arg.default() {
                self.visit_expr(e)
            }
        }
    }
}
impl<'a> Visitor<'a> for Bindings {
    fn visit_stmt(&mut self, s: &'a Stmt) {
        match s {
            Stmt::FunctionDef(f) => {
                for d in &f.decorator_list {
                    self.visit_expr(&d.expression)
                }
                self.visit_outer_parameters(&f.parameters);
                self.bind(f.name.as_str());
            }
            Stmt::ClassDef(c) => {
                for d in &c.decorator_list {
                    self.visit_expr(&d.expression)
                }
                if let Some(a) = &c.arguments {
                    self.visit_arguments(a)
                }
                self.bind(c.name.as_str());
            }
            Stmt::AnnAssign(a) => {
                // The annotation expression runs in its own scope. A name in
                // parentheses without a value creates no binding.
                if a.simple
                    && let Expr::Name(n) = &*a.target
                {
                    self.annotate(n.id.as_str(), a.start().to_usize());
                }
                if a.simple || a.value.is_some() || !matches!(&*a.target, Expr::Name(_)) {
                    self.visit_expr(&a.target);
                }
                if let Some(v) = &a.value {
                    self.visit_expr(v);
                }
            }
            Stmt::Import(i) => {
                for a in &i.names {
                    let name = a
                        .asname
                        .as_ref()
                        .map(|n| n.as_str())
                        .unwrap_or_else(|| a.name.split('.').next().unwrap());
                    self.imports.insert(self.key(name));
                }
            }
            Stmt::ImportFrom(i) => {
                for a in &i.names {
                    if a.name.as_str() != "*" {
                        self.imports
                            .insert(self.key(a.asname.as_ref().unwrap_or(&a.name).as_str()));
                    }
                }
            }
            Stmt::Global(g) => self.declare(&g.names, g.start().to_usize(), true),
            Stmt::Nonlocal(g) => self.declare(&g.names, g.start().to_usize(), false),
            _ => visitor::walk_stmt(self, s),
        }
    }
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Name(n) => {
                if matches!(n.ctx, ExprContext::Load) {
                    self.reads.insert(self.key(n.id.as_str()));
                } else {
                    self.bind(n.id.as_str());
                }
            }
            Expr::Lambda(l) => {
                if let Some(p) = &l.parameters {
                    self.visit_outer_parameters(p)
                }
            }
            Expr::Yield(_) | Expr::YieldFrom(_) => {
                self.generator = true;
                visitor::walk_expr(self, e);
            }
            Expr::ListComp(_) | Expr::DictComp(_) | Expr::SetComp(_) | Expr::Generator(_) => {
                // The first iterable is evaluated by the enclosing scope.
                // Only assignment expressions escape from the remaining clauses.
                let generators: &[ast::Comprehension] = match e {
                    Expr::ListComp(c) => &c.generators,
                    Expr::DictComp(c) => &c.generators,
                    Expr::SetComp(c) => &c.generators,
                    Expr::Generator(c) => &c.generators,
                    _ => unreachable!(),
                };
                if let Some(first) = generators.first() {
                    self.visit_expr(&first.iter);
                }
                struct Walrus<'a>(&'a mut Bindings);
                impl<'a> Visitor<'a> for Walrus<'_> {
                    fn visit_expr(&mut self, e: &'a Expr) {
                        if matches!(e, Expr::Lambda(_)) {
                            return;
                        }
                        if let Expr::Named(n) = e
                            && let Expr::Name(name) = &*n.target
                        {
                            self.0.bind(name.id.as_str());
                        }
                        visitor::walk_expr(self, e)
                    }
                }
                Walrus(self).visit_expr(e);
            }
            _ => visitor::walk_expr(self, e),
        }
    }
    fn visit_except_handler(&mut self, h: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(h) = h;
        if let Some(n) = &h.name {
            self.bind(n.as_str());
        }
        if let Some(t) = &h.type_ {
            self.visit_expr(t)
        }
        self.visit_body(&h.body);
    }
    fn visit_pattern(&mut self, pat: &'a Pattern) {
        match pat {
            Pattern::MatchAs(p) => {
                if let Some(n) = &p.name {
                    self.bind(n.as_str());
                }
            }
            Pattern::MatchStar(p) => {
                if let Some(n) = &p.name {
                    self.bind(n.as_str());
                }
            }
            Pattern::MatchMapping(p) => {
                for item in &p.items {
                    if let ast::MappingPatternItem::Rest(n) = item {
                        self.bind(n.as_str());
                    }
                }
            }
            _ => {}
        }
        visitor::walk_pattern(self, pat);
    }
}

pub fn docstring(body: &[Stmt]) -> Option<String> {
    if let Some(Stmt::Expr(e)) = body.first()
        && let Expr::StringLiteral(s) = &*e.value
    {
        // The first line is independent. Later lines lose only the common
        // space margin and retain empty lines so source positions stay valid.
        let text = pyaot_unicode::text::expand_tabs(s.value.to_str(), 8);
        let mut lines = text.split('\n');
        let mut doc = lines
            .next()
            .unwrap_or_default()
            .trim_start_matches(' ')
            .to_owned();
        let margin = lines
            .clone()
            .filter_map(|line| {
                let content = line.trim_start_matches(' ');
                (!content.is_empty()).then_some(line.len() - content.len())
            })
            .min()
            .unwrap_or(0);
        for line in lines {
            doc.push('\n');
            doc.push_str(&line[margin.min(line.len())..]);
        }
        return Some(doc);
    }
    None
}

pub fn mangle_signature(private: &str, sig: &mut Signature) -> Result<()> {
    if private.is_empty() {
        return Ok(());
    }
    let transform = |n: String| pyaot_abi::mangle(private, &n).into_owned();
    let mut seen = HashSet::new();
    for n in sig
        .positional
        .iter_mut()
        .chain(&mut sig.keyword_only)
        .chain(&mut sig.vararg)
        .chain(&mut sig.kwarg)
    {
        *n = transform(std::mem::take(n));
        if !seen.insert(n.clone()) {
            bail!("[E101] duplicate argument '{n}' in function definition")
        }
    }
    Ok(())
}

// Class metadata is derived from assignments, including assignments in
// nested functions, without crossing into the scope of a nested class.
pub fn class_body(class: &ast::StmtClassDef, string_annotations: bool) -> pyaot_abi::ClassBody {
    #[derive(Default)]
    struct Fields {
        attributes: BTreeSet<String>,
        has_function: bool,
        has_annotations: bool,
        depth: u32,
    }
    impl<'a> Visitor<'a> for Fields {
        fn visit_stmt(&mut self, s: &'a Stmt) {
            match s {
                Stmt::ClassDef(_) => {}
                Stmt::FunctionDef(f) => {
                    self.has_function = true;
                    self.depth += 1;
                    self.visit_body(&f.body);
                    self.depth -= 1;
                }
                Stmt::AnnAssign(node) => {
                    if self.depth == 0 && matches!(&*node.target, Expr::Name(_)) {
                        self.has_annotations = true;
                    }
                    if node.value.is_some() {
                        self.visit_expr(&node.target)
                    }
                }
                Stmt::AugAssign(_) => {}
                _ => visitor::walk_stmt(self, s),
            }
        }
        fn visit_expr(&mut self, e: &'a Expr) {
            if self.depth > 0
                && let Expr::Attribute(a) = e
                && a.ctx == ExprContext::Store
                && matches!(&*a.value,Expr::Name(n) if n.id.as_str()=="self")
            {
                self.attributes.insert(a.attr.to_string());
            }
            visitor::walk_expr(self, e)
        }
    }
    let mut f = Fields::default();
    f.visit_body(&class.body);
    pyaot_abi::ClassBody {
        static_attributes: f
            .attributes
            .into_iter()
            .map(|n| pyaot_abi::mangle(class.name.as_str(), &n).into_owned())
            .collect(),
        classdict_cell: !string_annotations && (f.has_function || f.has_annotations),
        string_annotations: string_annotations && f.has_annotations,
    }
}
