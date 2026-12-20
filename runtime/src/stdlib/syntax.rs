//! Data-only adapter for the ast library. This module only constructs
//! ordinary Python-level nodes. It cannot call the compiler or execute input.
use super::*;
use pyaot_unicode::literals;
use ruff_python_ast as ast;
use ruff_python_parser::{Mode, ParseOptions, parse_unchecked};
use ruff_text_size::{Ranged, TextRange, TextSize};
mod comments;
mod expressions;
mod patterns;
mod statements;

struct Tree<'a> {
    vm: &'a Vm,
    classes: &'a V,
    text: &'a str,
    original: Option<&'a literals::Original>,
    lines: Vec<usize>,
    comments: bool,
    tokens: &'a ast::token::Tokens,
    filename: &'a V,
    consumed: RefCell<std::collections::HashSet<TextSize>>,
    optimize: i64,
    depth: Cell<u32>,
    singletons: RefCell<HashMap<String, V>>,
}

fn list<T>(xs: impl IntoIterator<Item = T>, f: impl FnMut(T) -> Py) -> Py {
    Ok(V::list(xs.into_iter().map(f).collect::<Py<Vec<_>>>()?))
}
fn ident(name: &ast::Identifier) -> V {
    V::str(name.as_str())
}
fn opt_id(name: &Option<ast::Identifier>) -> V {
    name.as_ref().map(ident).unwrap_or_default()
}
fn empty() -> V {
    V::list(vec![])
}
fn syntax_error(msg: &str, file: &V, text: &str, offset: usize) -> V {
    let before = text.get(..offset).unwrap_or("");
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    let source = text.split_inclusive('\n').nth(line - 1).unwrap_or("");
    let fault = err(
        if msg == pyaot_unicode::indentation::TAB_ERROR {
            "TabError"
        } else if msg == "unexpected indent" {
            "IndentationError"
        } else {
            "SyntaxError"
        },
        msg,
    );
    if let Some(error) = fault.fault() {
        let attrs = error.members();
        attrs.put("msg", V::str(msg));
        attrs.put("filename", file.clone());
        attrs.put("lineno", V::int(line as i64));
        attrs.put("offset", V::int(col as i64));
        attrs.put("end_lineno", V::int(line as i64));
        attrs.put(
            "end_offset",
            V::int(if msg == pyaot_unicode::indentation::TAB_ERROR {
                0
            } else {
                col as i64 + 1
            }),
        );
        attrs.put("text", V::str(source));
    }
    fault
}

pub fn parse(vm: &mut Vm, args: &[V], kw: &Kw) -> Py {
    no_kw("parse", kw)?;
    arity("parse", args, 8, 8)?;
    let raw = args[0].as_str()?;
    if raw.len() >= u32::MAX as usize {
        return Err(overflow("source is too long"));
    }
    if raw.contains('\0') {
        return Err(err(
            "SyntaxError",
            "source code string cannot contain null bytes",
        ));
    }
    let filename = &args[1];
    let requested = args[2].as_str()?;
    let mut source = raw.to_string();
    let mode = match requested {
        "eval" => Mode::Expression,
        "exec" | "single" => Mode::Module,
        "func_type" => Mode::Module,
        _ => {
            return Err(value_error(
                "compile() mode must be 'exec', 'eval', 'single' or 'func_type'",
            ));
        }
    };
    let version = args[4].as_i64()?;
    let minor = if version < 0 {
        15
    } else {
        version.min(15) as u8
    };
    let optimize = args[5].as_i64()?;
    if !(-1..=2).contains(&optimize) {
        return Err(value_error("compile(): invalid optimize value"));
    }
    if requested == "func_type" {
        source = comments::signature(raw, filename)?;
    }
    let options =
        || ParseOptions::from(mode).with_target_version(ast::PythonVersion { major: 3, minor });
    let mut parsed = parse_unchecked(&source, options());
    if requested == "eval"
        && let Some(t) = parsed.tokens().iter().find(|t| {
            !matches!(
                t.kind(),
                ast::token::TokenKind::NonLogicalNewline | ast::token::TokenKind::Comment
            )
        })
        && t.kind() == ast::token::TokenKind::Indent
    {
        return Err(syntax_error(
            "unexpected indent",
            filename,
            &source,
            t.end().to_usize().saturating_sub(1),
        ));
    }
    if let Some(index) =
        pyaot_unicode::indentation::Indentation::first_error(&source, parsed.tokens())
    {
        return Err(syntax_error(
            pyaot_unicode::indentation::TAB_ERROR,
            filename,
            &source,
            index,
        ));
    }
    let mut last = 0;
    let mut lineno = 1;
    for (offset, msg) in literals::syntax_warnings(&source, parsed.tokens()) {
        lineno += source[last..offset].bytes().filter(|b| *b == b'\n').count() as i64;
        last = offset;
        if let Some(hook) = vm
            .modules
            .attr("warnings")
            .and_then(|m| m.attrs()?.attr("warn_explicit"))
        {
            let payload = [
                V::str(&msg),
                vm.classes["SyntaxWarning"].clone(),
                filename.clone(),
                V::int(lineno),
                args[7].clone(),
            ];
            if let Err(e) = vm.call(&hook, &payload, &Kw::new()) {
                if e.fault().is_some_and(|f| f.name == "SyntaxWarning") {
                    return Err(syntax_error(&msg, filename, &source, offset));
                }
                return Err(e);
            }
        } else {
            vm.warn("SyntaxWarning", &msg, 1)?;
        }
    }
    let original = literals::rewrite(&mut source, parsed.tokens());
    if original.is_some() {
        parsed = parse_unchecked(&source, options());
    }
    if let Some(e) = parsed
        .errors()
        .iter()
        .find(|e| !literals::class_keyword_error(&source, e.range(), &e.error))
    {
        return Err(syntax_error(
            &e.error.to_string(),
            filename,
            &source,
            e.start().to_usize(),
        ));
    }
    comments::check_version(&source, filename, parsed.tokens(), minor)?;
    if let Some(e) = parsed.unsupported_syntax_errors().iter().find(|e| {
        !matches!(
            e.kind,
            ruff_python_parser::UnsupportedSyntaxErrorKind::ParenthesizedContextManager
        )
    }) {
        return Err(syntax_error(
            &e.to_string(),
            filename,
            &source,
            e.start().to_usize(),
        ));
    }
    let text = original.as_ref().map_or(&*source, |s| &s.text);
    let lines = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let builder = Tree {
        vm,
        classes: &args[6],
        text: &source,
        original: original.as_ref(),
        lines,
        comments: args[3].identical(&V::TRUE),
        tokens: parsed.tokens(),
        filename,
        consumed: RefCell::default(),
        optimize,
        depth: Cell::new(0),
        singletons: RefCell::default(),
    };
    match parsed.syntax() {
        ast::Mod::Expression(e) => builder.plain("Expression", [builder.expr(&e.body)?]),
        ast::Mod::Module(m) => {
            if requested == "func_type" {
                let [ast::Stmt::Expr(s)] = m.body.as_slice() else {
                    return Err(syntax_error("invalid syntax", filename, raw, 0));
                };
                let ast::Expr::Tuple(l) = &*s.value else {
                    return Err(syntax_error("invalid syntax", filename, raw, 0));
                };
                let [params, result] = l.elts.as_slice() else {
                    return Err(syntax_error("invalid syntax", filename, raw, 0));
                };
                let ast::Expr::List(t) = params else {
                    return Err(syntax_error("invalid syntax", filename, raw, 0));
                };
                return builder.plain(
                    "FunctionType",
                    [builder.exprs(&t.elts)?, builder.expr(result)?],
                );
            }
            let body = builder.stmts(&m.body)?;
            if requested == "single" {
                if m.body.is_empty()
                    || m.body
                        .windows(2)
                        .any(|s| builder.point(s[0].end()).0 < builder.point(s[1].start()).0)
                {
                    return Err(syntax_error(
                        "multiple statements found while compiling a single statement",
                        filename,
                        raw,
                        0,
                    ));
                }
                return builder.plain("Interactive", [body]);
            }
            builder.plain("Module", [body, builder.type_ignores()?])
        }
    }
}
impl Tree<'_> {
    fn nested<T>(&self, f: impl FnOnce() -> Py<T>) -> Py<T> {
        let d = self.depth.get();
        if d > 450 {
            return Err(err("RecursionError", "AST nesting too deep"));
        }
        self.depth.set(d + 1);
        let result = f();
        self.depth.set(d);
        result
    }
    fn point(&self, offset: TextSize) -> (i64, i64) {
        let offset = self
            .original
            .map_or(offset.to_usize(), |s| s.offset(offset.to_usize()));
        let line = self.lines.partition_point(|&start| start <= offset).max(1);
        (line as i64, (offset - self.lines[line - 1]) as i64)
    }
    fn plain<const N: usize>(&self, name: &str, values: [V; N]) -> Py {
        let invalid = || ty(format!("invalid ast.{name} schema"));
        let cls = self.classes.attr(name).ok_or_else(invalid)?;
        let fields = cls
            .attrs()
            .and_then(|ns| ns.attr("_fields"))
            .unwrap_or_else(|| V::tuple(vec![]));
        let Some(Obj::Tuple(fields)) = fields.obj() else {
            return Err(invalid());
        };
        if fields.len() != N {
            return Err(invalid());
        }
        let obj = self.vm.allocate_instance(&cls)?;
        let ns = obj.attrs().ok_or_else(invalid)?;
        for (key, val) in fields.iter().zip(values) {
            ns.put(key.as_str()?, val);
        }
        Ok(obj)
    }
    fn node<const N: usize>(&self, name: &str, r: impl Ranged, values: [V; N]) -> Py {
        let obj = self.plain(name, values)?;
        let attrs = obj.attrs().ok_or_else(|| ty("invalid AST instance"))?;
        let (start, col) = self.point(r.start());
        let (end, last) = self.point(r.end());
        for (name, n) in [
            ("lineno", start),
            ("col_offset", col),
            ("end_lineno", end),
            ("end_col_offset", last),
        ] {
            attrs.put(name, V::int(n))
        }
        Ok(obj)
    }
    fn operator(&self, op: impl std::fmt::Debug) -> Py {
        let name = format!("{op:?}");
        if let Some(x) = self.singletons.borrow().get(&name) {
            return Ok(x.clone());
        }
        let value = self.plain(&name, [])?;
        self.singletons.borrow_mut().insert(name, value.clone());
        Ok(value)
    }
}

impl Vm {
    pub fn invalid_call_keywords(&mut self, callable: &V, args: &V, kw: &V, error: V) -> Py {
        let Some(ast) = self.modules.attr("_ast").and_then(|m| m.attrs()) else {
            return Err(error);
        };
        let Some(base) = ast.attr("AST") else {
            return Err(error);
        };
        let cls = match callable.obj() {
            Some(Obj::Class(_)) => callable.clone(),
            Some(Obj::Bound(f, receiver))
                if self
                    .class_lookup(&base, "__replace__")
                    .is_some_and(|v| v.identical(f)) =>
            {
                self.type_of(receiver)?
            }
            _ => return Err(error),
        };
        if !self.subtype(&cls, &base) {
            return Err(error);
        }
        let Some(report) = ast.attr("_invalid_keyword") else {
            return Err(error);
        };
        self.call(&report, &[cls, args.clone(), kw.clone()], &Kw::new())?;
        Err(error)
    }
}
