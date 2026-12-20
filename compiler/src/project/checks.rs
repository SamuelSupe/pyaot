//! Checks that apply to a complete source file, including unreachable suites.
//! Run before resolving imports or folding constant branches.
use super::Source;
use anyhow::{Result, bail};
use ruff_python_ast::{
    self as ast, Expr, ExprContext, Pattern, Stmt,
    visitor::{self, Visitor},
};
use ruff_text_size::Ranged;

pub(super) fn validate(src: &Source) -> Result<()> {
    let mut check = Checks::default();
    check.visit_body(&src.body);
    if let Some((offset, message)) = check.error {
        let (line, col) = src.loc(offset);
        bail!("{}:{line}:{col} [E101] {message}", src.file)
    }
    Ok(())
}

// 3.15's code generator has 21 static block records per code object.
// Separate scopes do not consume their enclosing frame's block budget.
const MAX_BLOCKS: usize = 21;
#[derive(Default)]
struct Checks {
    depth: usize,
    last_block: Option<usize>,
    error: Option<(usize, &'static str)>,
}
impl Checks {
    fn fail(&mut self, site: &impl Ranged, text: &'static str) {
        self.error.get_or_insert((site.start().to_usize(), text));
    }
    fn binding(&mut self, name: &str, site: &impl Ranged) {
        if name == "__debug__" {
            self.fail(site, "cannot assign to __debug__")
        }
    }
    fn target(&mut self, name: &str, ctx: ExprContext, site: &Expr) {
        if name == "__debug__" {
            match ctx {
                ExprContext::Store => self.binding(name, site),
                ExprContext::Del => self.fail(site, "cannot delete __debug__"),
                _ => {}
            }
        }
    }
    fn push(&mut self, site: &impl Ranged) {
        self.depth += 1;
        if self.depth == MAX_BLOCKS {
            self.last_block.get_or_insert(site.start().to_usize());
        }
        if self.depth > MAX_BLOCKS {
            self.fail(site, "too many statically nested blocks")
        }
    }
    fn local(&mut self, body: &[Stmt], function: bool, is_async: bool) {
        let outer = std::mem::replace(&mut self.depth, usize::from(is_async));
        let saved = self.last_block.take();
        self.visit_body(body);
        // Coroutines and generators need an implicit StopIteration handler.
        // Detect yield only for bodies that reached the block limit.
        if let Some(offset) = self.last_block
            && function
            && !is_async
            && crate::sema::Bindings::generator_body(body)
        {
            self.error = Some((offset, "too many statically nested blocks"))
        }
        self.last_block = saved;
        self.depth = outer;
    }
}
impl<'a> Visitor<'a> for Checks {
    fn visit_stmt(&mut self, s: &'a Stmt) {
        if self.error.is_some() {
            return;
        }
        let start = self.depth;
        match s {
            Stmt::FunctionDef(f) => {
                self.binding(f.name.as_str(), s);
                for d in &f.decorator_list {
                    self.visit_decorator(d)
                }
                if let Some(params) = &f.type_params {
                    self.visit_type_params(params)
                }
                self.visit_parameters(&f.parameters);
                if let Some(value) = &f.returns {
                    self.visit_annotation(value)
                }
                self.local(&f.body, true, f.is_async);
            }
            Stmt::ClassDef(c) => {
                self.binding(c.name.as_str(), s);
                for d in &c.decorator_list {
                    self.visit_decorator(d)
                }
                if let Some(params) = &c.type_params {
                    self.visit_type_params(params)
                }
                if let Some(args) = &c.arguments {
                    self.visit_arguments(args)
                }
                self.local(&c.body, false, false);
            }
            Stmt::For(f) => {
                self.push(s);
                self.visit_expr(&f.iter);
                self.visit_expr(&f.target);
                self.visit_body(&f.body);
                self.depth = start;
                self.visit_body(&f.orelse)
            }
            Stmt::While(w) => {
                self.push(s);
                self.visit_expr(&w.test);
                self.visit_body(&w.body);
                self.depth = start;
                self.visit_body(&w.orelse)
            }
            Stmt::With(w) => {
                for item in &w.items {
                    self.visit_expr(&item.context_expr);
                    self.push(item);
                    if let Some(target) = &item.optional_vars {
                        self.visit_expr(target)
                    }
                }
                self.visit_body(&w.body)
            }
            Stmt::Try(t) => {
                if !t.finalbody.is_empty() {
                    self.push(s)
                }
                let cleanup = self.depth;
                if !t.handlers.is_empty() {
                    self.push(s)
                }
                self.visit_body(&t.body);
                for h in &t.handlers {
                    self.visit_except_handler(h)
                }
                self.depth = cleanup;
                self.visit_body(&t.orelse);
                self.visit_body(&t.finalbody);
            }
            _ => visitor::walk_stmt(self, s),
        }
        self.depth = start
    }
    fn visit_expr(&mut self, e: &'a Expr) {
        if self.error.is_some() {
            return;
        }
        let outer = self.depth;
        match e {
            Expr::Name(n) => self.target(n.id.as_str(), n.ctx, e),
            Expr::Attribute(a) => self.target(a.attr.as_str(), a.ctx, e),
            Expr::Lambda(l) => {
                if let Some(p) = &l.parameters {
                    self.visit_parameters(p)
                }
                self.depth = 0;
                self.visit_expr(&l.body);
                self.depth = outer;
                return;
            }
            Expr::ListComp(_) | Expr::SetComp(_) | Expr::DictComp(_) => self.push(e),
            Expr::Generator(_) => self.depth = 0,
            _ => {}
        }
        visitor::walk_expr(self, e);
        self.depth = outer
    }
    fn visit_except_handler(&mut self, h: &'a ast::ExceptHandler) {
        let ast::ExceptHandler::ExceptHandler(handler) = h;
        if let Some(name) = &handler.name {
            self.binding(name.as_str(), h)
        }
        let outer = self.depth;
        self.push(h);
        visitor::walk_except_handler(self, h);
        self.depth = outer;
    }
    fn visit_parameter(&mut self, p: &'a ast::Parameter) {
        self.binding(p.name.as_str(), &p.name);
        visitor::walk_parameter(self, p);
    }
    fn visit_type_param(&mut self, p: &'a ast::TypeParam) {
        self.binding(p.name().as_str(), p);
        if p.name().as_str() == "__classdict__" {
            self.fail(
                p,
                "reserved name '__classdict__' cannot be used for type parameter",
            )
        }
        visitor::walk_type_param(self, p);
    }
    fn visit_keyword(&mut self, k: &'a ast::Keyword) {
        if let Some(arg) = &k.arg {
            self.binding(arg.as_str(), k)
        }
        visitor::walk_keyword(self, k);
    }
    fn visit_alias(&mut self, a: &'a ast::Alias) {
        let name = a
            .asname
            .as_ref()
            .map(|n| n.as_str())
            .unwrap_or_else(|| a.name.as_str().split('.').next().unwrap());
        self.binding(name, a)
    }
    fn visit_pattern(&mut self, p: &'a Pattern) {
        match p {
            Pattern::MatchAs(a) => {
                if let Some(n) = &a.name {
                    self.binding(n.as_str(), p)
                }
            }
            Pattern::MatchStar(a) => {
                if let Some(n) = &a.name {
                    self.binding(n.as_str(), p)
                }
            }
            Pattern::MatchMapping(a) => {
                for item in &a.items {
                    if let ast::MappingPatternItem::Rest(n) = item {
                        self.binding(n.as_str(), n)
                    }
                }
            }
            _ => {}
        }
        visitor::walk_pattern(self, p)
    }
    fn visit_pattern_keyword(&mut self, k: &'a ast::PatternKeyword) {
        self.binding(k.attr.as_str(), &k.pattern);
        visitor::walk_pattern_keyword(self, k)
    }
}
