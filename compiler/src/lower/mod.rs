mod annotations;
mod captures;
mod control;
mod expr;
mod literal;
mod metadata;
mod pattern;
mod stmt;
use crate::{
    mir::{Block, Exit, Function, Instruction, Label, Reg, Rhs},
    project::Source,
    sema::{self, Bindings},
};
use anyhow::{Context, Result, bail};
use pyaot_abi::{self as abi, Code, Literal, Op, Program, Scope, Signature};
use ruff_python_ast::{self as ast, Expr, Stmt, visitor::Visitor};
use ruff_text_size::Ranged;
use std::collections::{BTreeSet, HashMap};

#[derive(Default)]
pub struct Unit {
    pub program: Program,
    pub functions: Vec<Function>,
    names: HashMap<String, u32>,
    constants: HashMap<Literal, u32>,
    pub warnings: BTreeSet<String>,
    defer_dynamic_code: bool,
    blocked: crate::diagnostics::Blockers,
}
const DYNAMIC_BUILTINS: [&str; 3] = ["eval", "exec", "compile"];

impl Unit {
    pub fn compile(sources: &[Source], defer_dynamic_code: bool) -> Result<Self> {
        let mut u = Self {
            defer_dynamic_code,
            ..Default::default()
        };
        u.program.abi = abi::VERSION;
        let result = u.lower_sources(sources);
        std::mem::take(&mut u.blocked).finish(result)?;
        for (fun, meta) in u.functions.iter_mut().zip(&u.program.functions) {
            let at = || {
                format!(
                    "{}:{}:1 [E500] MIR verification in {}",
                    meta.file, meta.line, meta.qualname
                )
            };
            fun.verify(&u.program).with_context(at)?;
            fun.releases().with_context(at)?;
            fun.verify(&u.program).with_context(at)?;
        }
        Ok(u)
    }
    fn lower_sources(&mut self, sources: &[Source]) -> Result<()> {
        for src in sources {
            let mut code = Code {
                name: "<module>".into(),
                qualname: "<module>".into(),
                module: src.module.clone(),
                file: src.file.clone(),
                scope: Scope::Module,
                line: 1,
                doc: sema::docstring(&src.body),
                ..Default::default()
            };
            let mut bindings = Bindings::default();
            bindings.visit_body(&src.body);
            let module_overrides = DYNAMIC_BUILTINS
                .into_iter()
                .filter(|name| bindings.binds(name))
                .collect();
            bindings
                .apply(&mut code, &BTreeSet::new(), src)
                .with_context(|| src.chain.clone())?;
            let entry = Lower::compile(
                self,
                src,
                code,
                BTreeSet::new(),
                module_overrides,
                String::new(),
                |l| l.suite(&src.body),
            )
            .with_context(|| src.chain.clone())?;
            self.program.modules.push(abi::Module {
                name: src.module.clone(),
                entry,
                package: src.package,
                namespace: src.file.starts_with("<namespace>/"),
            });
        }
        Ok(())
    }
    fn name(&mut self, s: &str) -> u32 {
        if let Some(&n) = self.names.get(s) {
            return n;
        }
        let n = self.program.names.len() as u32;
        self.names.insert(s.into(), n);
        self.program.names.push(s.into());
        n
    }
    fn literal(&mut self, l: Literal) -> u32 {
        if let Some(&n) = self.constants.get(&l) {
            return n;
        }
        let n = self.program.literals.len() as u32;
        self.constants.insert(l.clone(), n);
        self.program.literals.push(l);
        n
    }
}

struct LoopTarget {
    star_depth: usize,
    done: Label,
    next: Label,
    depth: usize,
    iterator: Option<Reg>,
}
struct Cleanup {
    gate: Label,
    why: Reg,
    exception: Reg,
    targets: Vec<(Label, usize)>,
}

struct Lower<'a> {
    unit: &'a mut Unit,
    src: &'a Source,
    code: Code,
    outer: BTreeSet<String>,
    module_overrides: BTreeSet<&'static str>,
    blocks: Vec<Block>,
    at: Label,
    fail: Label,
    slots: Reg,
    line: u32,
    position: u32,
    loops: Vec<LoopTarget>,
    cleanup: Vec<Cleanup>,
    return_value: Reg,
    ret: Label,
    in_star: usize,
    try_depth: usize,
    type_names: HashMap<String, Reg>,
    header_types: Option<Reg>,
    lexical_types: BTreeSet<String>,
    private: String,
    inline_class: bool,
    seen_constants: BTreeSet<u32>,
    references: Vec<(Op, u32)>,
}

impl<'a> Lower<'a> {
    fn compile(
        unit: &'a mut Unit,
        src: &'a Source,
        code: Code,
        outer: BTreeSet<String>,
        module_overrides: BTreeSet<&'static str>,
        private: String,
        body: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<u32> {
        let id = unit.program.functions.len() as u32;
        unit.program.functions.push(Code::default());
        unit.functions.push(Function {
            blocks: vec![],
            slots: 0,
        });

        let line = code.line;
        let mut me = Self {
            unit,
            src,
            code,
            outer,
            module_overrides,
            private,
            blocks: vec![Block::default()],
            at: 0,
            fail: 1,
            slots: 1,
            line,
            position: 0,
            loops: vec![],
            cleanup: vec![],
            return_value: 0,
            ret: 2,
            in_star: 0,
            try_depth: 0,
            type_names: HashMap::new(),
            inline_class: false,
            header_types: None,
            lexical_types: BTreeSet::new(),
            seen_constants: BTreeSet::new(),
            references: Vec::new(),
        };
        me.code.positions.push([line, line, 0, 0]);
        me.blocks.push(Block {
            end: Some(Exit::Propagate),
            ..Default::default()
        });
        me.blocks.push(Block {
            end: Some(Exit::Return(0)),
            ..Default::default()
        });
        // The class namespace setup runs on its first source line before
        // the first statement, even when a decorator precedes the header.
        if me.code.scope == Scope::Class {
            me.trace_line();
        }
        body(&mut me)?;
        if me.open() {
            me.note_none();
            let none = me.imm(abi::NONE);
            me.end(Exit::Return(none));
        }
        me.code.slots = me.slots;
        me.resolve_captures();
        me.resolve_references();
        me.debug_edges();
        me.unit.program.functions[id as usize] = me.code;
        me.unit.functions[id as usize] = Function {
            blocks: me.blocks,
            slots: me.slots,
        };
        Ok(id)
    }
    fn child(
        &mut self,
        code: Code,
        bindings: Bindings,
        body: impl FnOnce(&mut Lower<'_>) -> Result<()>,
    ) -> Result<u32> {
        self.child_with_params(code, bindings, None, body)
    }
    fn child_with_params(
        &mut self,
        mut code: Code,
        bindings: Bindings,
        params: Option<&ast::TypeParams>,
        body: impl FnOnce(&mut Lower<'_>) -> Result<()>,
    ) -> Result<u32> {
        let mut parameters = self.lexical_types.clone();
        let mut outer = self.outer.clone();
        if matches!(self.code.scope, Scope::Function | Scope::Comprehension) {
            for n in self.code.locals.iter().chain(&self.code.globals) {
                parameters.remove(n);
            }
            outer.extend(self.code.locals.iter().cloned());
            for name in &self.code.globals {
                outer.remove(name);
            }
        } else if self.code.scope == Scope::Class {
            outer.insert("__class__".to_string());
            outer.insert("__classdict__".to_string());
        }
        let private = if code.scope == Scope::Class {
            code.name.clone()
        } else {
            self.private.clone()
        };
        if let Some(params) = params {
            for param in params {
                parameters.insert(abi::mangle(&private, param.name()).into_owned());
            }
        }
        sema::mangle_signature(&private, &mut code.signature)?;
        bindings.reject_type_nonlocals(&parameters, self.src)?;
        bindings.apply(&mut code, &outer, self.src)?;
        code.qualname = match self.code.scope {
            _ if self.code.globals.contains(&code.name) => code.name.clone(),
            Scope::Module => code.name.clone(),
            Scope::Class => format!("{}.{}", self.code.qualname, code.name),
            _ => format!("{}.<locals>.{}", self.code.qualname, code.name),
        };
        code.file = self.code.file.clone();
        code.module = self.code.module.clone();
        let inline_class = code.scope == Scope::Comprehension
            && !code.generator
            && (self.code.scope == Scope::Class || self.inline_class);
        let id = Lower::compile(
            self.unit,
            self.src,
            code,
            outer,
            self.module_overrides.clone(),
            private,
            |child| {
                child.inline_class = inline_class;
                child.lexical_types = parameters;
                body(child)
            },
        )?;
        self.code.constants.push(abi::SourceConstant::Child(id));
        Ok(id)
    }
    fn locate(&mut self, node: &impl Ranged) {
        let span = self.src.span(node);
        self.line = span[0];
        if self.code.positions[self.position as usize] != span {
            self.position = self.code.positions.len() as u32;
            self.code.positions.push(span);
        }
    }
    fn pos(&self, n: &impl Ranged) -> u32 {
        self.src.loc(n.start().to_usize()).0
    }
    fn dynamic_builtin(&self, name: &str) -> bool {
        // Class namespaces do not enclose method bodies. Explicit globals
        // also bypass a shadowing name in an enclosing function.
        DYNAMIC_BUILTINS.contains(&name)
            && !self.module_overrides.contains(name)
            && !self.type_names.contains_key(name)
            && !self.code.locals.iter().any(|local| local == name)
            && (self.code.globals.iter().any(|decl| decl == name)
                || !(self.outer.contains(name) || self.lexical_types.contains(name)))
    }
    fn diagnostic(
        &self,
        n: &impl Ranged,
        code: &str,
        msg: impl std::fmt::Display,
    ) -> anyhow::Error {
        let (line, col) = self.src.loc(n.start().to_usize());
        anyhow::anyhow!("{}:{line}:{col} [{code}] {msg}", self.src.file)
    }
    fn new_block(&mut self) -> Label {
        let x = self.blocks.len();
        self.blocks.push(Block::default());
        x
    }
    fn start(&mut self, b: Label) {
        self.at = b;
    }
    fn open(&self) -> bool {
        self.blocks[self.at].end.is_none()
    }
    fn end(&mut self, t: Exit) {
        debug_assert!(self.open());
        self.blocks[self.at].end = Some(t);
    }
    fn go(&mut self, b: Label) {
        if self.open() {
            self.end(Exit::Jump(b));
        }
    }
    fn reg(&mut self) -> Reg {
        let x = self.slots;
        self.slots += 1;
        x
    }
    fn assign(&mut self, dest: Reg, expr: Rhs) {
        debug_assert!(self.open());
        let pins = self.loops.iter().filter_map(|l| l.iterator).collect();
        self.blocks[self.at].body.push(Instruction {
            dest,
            expr,
            position: self.position,
            fail: self.fail,
            pins,
            release: vec![],
            unwind: vec![],
        });
    }
    fn copy_to(&mut self, dest: Reg, val: Reg) {
        self.assign(dest, Rhs::Call(Op::Copy, 0, vec![val]))
    }
    fn imm(&mut self, k: u64) -> Reg {
        let r = self.reg();
        self.assign(r, Rhs::Immediate(k));
        r
    }
    fn op(&mut self, op: Op, k: u32, rs: &[Reg]) -> Reg {
        let r = self.reg();
        self.assign(r, Rhs::Call(op, k, rs.to_vec()));
        r
    }
    fn sym(&mut self, op: Op, n: &str, rs: &[Reg]) -> Reg {
        let k = if matches!(
            op,
            Op::Load
                | Op::Store
                | Op::Delete
                | Op::Unbind
                | Op::OuterStore
                | Op::GetAttr
                | Op::GetMethod
                | Op::SetAttr
                | Op::DelAttr
                | Op::ImportFrom
        ) {
            self.unit.name(&abi::mangle(&self.private, n))
        } else {
            self.unit.name(n)
        };
        if matches!(
            op,
            Op::Load
                | Op::Store
                | Op::Delete
                | Op::GetAttr
                | Op::GetMethod
                | Op::SetAttr
                | Op::DelAttr
                | Op::ImportFrom
        ) {
            self.references.push((op, k));
        }
        self.op(op, k, rs)
    }
    fn ct(&mut self, l: Literal) -> Reg {
        let k = self.unit.literal(l);
        self.op(Op::Constant, k, &[])
    }
    fn text(&mut self, t: &str) -> Reg {
        self.ct(Literal::Text(t.into()))
    }
    fn truth(&mut self, r: Reg, yes: Label, no: Label) {
        let b = self.op(Op::Truth, 0, &[r]);
        self.end(Exit::Test(b, abi::TRUE, yes, no))
    }
    fn suspend(&mut self, value: Reg) {
        let resume = self.new_block();
        self.end(Exit::Yield(value, resume));
        self.start(resume)
    }
    fn yield_from(&mut self, r: Reg, is_await: bool) -> Reg {
        self.delegate_from(r, is_await, if is_await { 0 } else { 1 })
    }
    fn delegate_from(&mut self, r: Reg, is_await: bool, context: u32) -> Reg {
        let it = self.op(
            if is_await { Op::AwaitIter } else { Op::Iter },
            context,
            &[r],
        );
        let top = self.new_block();
        let send = self.new_block();
        let end = self.new_block();
        self.go(top);
        self.start(top);
        let v = self.op(Op::Delegate, is_await as u32, &[it]);
        self.end(Exit::Test(v, abi::END, end, send));
        self.start(send);
        self.suspend(v);
        self.go(top);
        self.start(end);
        self.op(Op::Delegated, 0, &[])
    }
    fn debug_edges(&mut self) {
        // An empty merge block inherits the closest preceding source site.
        let mut last = 0;
        let sites = self
            .blocks
            .iter()
            .map(|block| {
                let first = block.body.first().map_or(last, |i| i.position);
                last = block.body.last().map_or(first, |i| i.position);
                (first, last)
            })
            .collect::<Vec<_>>();
        self.code.statements = self
            .blocks
            .iter()
            .flat_map(|block| &block.body)
            .filter(|ins| matches!(ins.expr, Rhs::Call(Op::TraceLine, 0 | 1, _)))
            .map(|ins| self.code.positions[ins.position as usize][0])
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        // Resolve empty join blocks to their actual source destination.
        // A branch callback belongs to the operation that chose the edge,
        // never to cleanup bookkeeping that happens to share its span.
        let targets = (0..self.blocks.len())
            .map(|mut i| {
                for _ in 0..self.blocks.len() {
                    let block = &self.blocks[i];
                    if !block.body.is_empty() {
                        break;
                    }
                    if let Some(Exit::Jump(to)) = block.end {
                        i = to
                    } else {
                        break;
                    }
                }
                sites[i].0
            })
            .collect::<Vec<_>>();
        for (i, b) in self.blocks.iter_mut().enumerate() {
            let from = sites[i].1;
            match b.end {
                Some(Exit::Test(test, _, yes, no)) => {
                    let mut destinations = (targets[yes], targets[no]);
                    if let Some(ins) = b.body.last_mut().filter(|ins| ins.dest == test)
                        && let Rhs::Call(op @ (Op::Truth | Op::Matches | Op::Next), k, _) =
                            &mut ins.expr
                    {
                        *k = self.code.edges.len() as u32 + 1;
                        if *op == Op::Next {
                            destinations = (destinations.1, destinations.0);
                        }
                    }
                    self.code
                        .edges
                        .extend([[from, 2, destinations.0], [from, 3, destinations.1]]);
                }
                Some(Exit::Jump(to)) if !b.body.is_empty() => {
                    self.code.edges.push([from, 1, sites[to].0])
                }
                Some(Exit::Yield(_, to)) => self.code.edges.push([from, 4, sites[to].0]),
                Some(Exit::Return(_)) if !b.body.is_empty() => {
                    self.code.edges.push([from, 5, from])
                }
                _ => {}
            }
        }
    }
    fn trace_line(&mut self) {
        self.op(Op::TraceLine, 0, &[]);
    }
    fn suite(&mut self, body: &[Stmt]) -> Result<()> {
        for s in body {
            // Continue lowering unreachable syntax so invalid statements cannot
            // silently get accepted after a return or break.
            if !self.open() {
                let b = self.new_block();
                self.start(b);
            }
            self.locate(s);
            if !matches!(s, Stmt::Global(_) | Stmt::Nonlocal(_) | Stmt::While(_)) {
                self.trace_line()
            }
            self.stmt(s)?;
        }
        Ok(())
    }
}
