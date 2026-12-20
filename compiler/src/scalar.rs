//! Guarded integer functions. Each scalar slot is either a tagged immediate
//! or an internal sentinel. No heap reference is speculatively duplicated.
//! Every local side exit rejoins the *same operation* in the generic CFG.
use crate::mir::{Exit, Function, Reg, Rhs};
use pyaot_abi::{self as abi, Code, Op, Program, Scope};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::{self, Write},
};

pub const DECLARATIONS: &str = r#"
@pyaot_pending_signals = external global i64
declare i32 @pyaot_tracing(ptr)
declare i64 @pyaot_scalar_arg(ptr, ptr, i32)
declare i32 @pyaot_exact_range(ptr, ptr)
declare void @pyaot_restore_local(ptr, ptr, i32, i64)
declare i64 @pyaot_range_class(ptr)
declare i64 @pyaot_range_iterator(i64, i64)
"#;

#[derive(Default)]
pub struct Plan {
    loads: BTreeSet<Reg>,
    calls: BTreeMap<Reg, Reg>,
    iterators: BTreeSet<Reg>,
    locals: BTreeMap<u32, usize>,
    parameters: BTreeSet<usize>,
}
impl Plan {
    pub fn analyze(
        p: &Program,
        c: &Code,
        fun: &Function,
        allow_range: bool,
    ) -> Result<Self, &'static str> {
        if c.scope != Scope::Function || c.generator || c.coroutine {
            return Err("not an ordinary function");
        }
        if !c.cellvars.is_empty() || !c.freevars.is_empty() {
            return Err("lexical cells");
        }
        if fun.slots > 256 || c.locals.len() > 96 {
            return Err("specialization budget");
        }
        if c.signature.vararg.is_some() || c.signature.kwarg.is_some() {
            return Err("variadic arguments");
        }
        let mut plan = Self::default();
        for param in c.signature.parameters() {
            let Some(index) = c.locals.iter().position(|n| n == param) else {
                return Err("dynamic parameter");
            };
            plan.parameters.insert(index);
        }
        let mut uses: BTreeMap<Reg, Vec<(Op, usize, Reg)>> = BTreeMap::new();
        let mut exits = BTreeSet::new();
        let mut numeric = false;
        let mut nexts = vec![];
        let mut invokes = BTreeSet::new();
        let mut iter_ops = BTreeSet::new();
        for b in &fun.blocks {
            let end = b.end.as_ref().unwrap();
            if let Some(r) = end.value() {
                exits.insert(r);
            }
            if matches!(end, Exit::Yield(..) | Exit::Unreachable) {
                return Err("suspension or raising statement");
            }
            for (index, ins) in b.body.iter().enumerate() {
                let Rhs::Call(op, k, args) = &ins.expr else {
                    continue;
                };
                if ins.fail != 1 {
                    return Err("protected region");
                }
                for (i, &r) in args.iter().enumerate() {
                    uses.entry(r).or_default().push((*op, i, ins.dest));
                }
                match op {
                    Op::Load | Op::Store => {
                        let name = &p.names[*k as usize];
                        if let Some(local) = c.locals.iter().position(|n| n == name) {
                            if name == "__annotations__" {
                                return Err("deferred annotations");
                            }
                            plan.locals.insert(*k, local);
                        } else if *op == Op::Load && name == "range" && allow_range {
                            plan.loads.insert(ins.dest);
                        } else {
                            return Err("nonlocal access");
                        }
                    }
                    Op::Binary | Op::Inplace => {
                        if !matches!(
                            p.names[*k as usize].as_str(),
                            "+" | "-" | "*" | "&" | "|" | "^" | "//" | "%"
                        ) {
                            return Err("dynamic binary protocol");
                        }
                        numeric = true;
                    }
                    Op::Compare => {
                        if !matches!(
                            p.names[*k as usize].as_str(),
                            "==" | "!=" | "<" | "<=" | ">" | ">="
                        ) {
                            return Err("non-numeric comparison");
                        }
                        numeric = true;
                    }
                    Op::Unary => {
                        if !matches!(p.names[*k as usize].as_str(), "+" | "-" | "~" | "not") {
                            return Err("dynamic unary protocol");
                        }
                    }
                    Op::TraceLine | Op::Copy | Op::Truth => {}
                    Op::Call1 | Op::Call2 if allow_range => {
                        let Some(next) = b.body.get(index + 1) else {
                            return Err("escaping call");
                        };
                        if !matches!(&next.expr,Rhs::Call(Op::Iter,_,a) if a[0]==ins.dest) {
                            return Err("unproven call target");
                        }
                        invokes.insert(ins.dest);
                    }
                    Op::Iter if allow_range => {
                        iter_ops.insert(ins.dest);
                    }
                    Op::Next if allow_range => nexts.push(args[0]),
                    _ => return Err("observable or object operation"),
                }
            }
        }
        if !numeric {
            return Err("no numeric kernel");
        }
        // A range may be virtualized only if neither its class, the range,
        // nor its iterator can be observed outside the exact built-in protocol.
        for &r in &plan.loads {
            let Some([(Op::Call1 | Op::Call2, 0, call)]) = uses.get(&r).map(Vec::as_slice) else {
                return Err("range value escapes");
            };
            let Some([(Op::Iter, 0, iter)]) = uses.get(call).map(Vec::as_slice) else {
                return Err("range result escapes");
            };
            let Some([(Op::Next, _, _)]) = uses.get(iter).map(Vec::as_slice) else {
                return Err("iterator escapes");
            };
            if exits.contains(&r) || exits.contains(call) || exits.contains(iter) {
                return Err("range result observed");
            }
            plan.calls.insert(*call, *iter);
            plan.iterators.insert(*iter);
        }
        if !invokes.iter().all(|v| plan.calls.contains_key(v))
            || iter_ops != plan.iterators
            || !nexts.iter().all(|x| plan.iterators.contains(x))
        {
            return Err("unproven iterator");
        }
        Ok(plan)
    }
    pub fn range_count(&self) -> usize {
        self.iterators.len()
    }
    pub fn emit(
        &self,
        s: &mut String,
        c: &Code,
        p: &Program,
        fun: &Function,
    ) -> Result<BTreeSet<usize>, fmt::Error> {
        for i in 0..c.locals.len() {
            writeln!(
                s,
                "  %local{i} = alloca i64\n  store i64 {}, ptr %local{i}",
                abi::UNBOUND
            )?;
        }
        for r in 0..fun.slots {
            writeln!(
                s,
                "  %s{r} = alloca i64\n  store i64 {}, ptr %s{r}",
                abi::NONE
            )?;
        }
        for r in &self.iterators {
            writeln!(s, "  %limit{r} = alloca i64\n  store i64 1, ptr %limit{r}")?;
        }
        writeln!(
            s,
            "  %tracing = call i32 @pyaot_tracing(ptr %ctx)\n  %istraced = icmp ne i32 %tracing, 0\n  br i1 %istraced, label %b0, label %untraced\nuntraced:"
        )?;
        for &i in &self.parameters {
            writeln!(
                s,
                "  %arg{i} = call i64 @pyaot_scalar_arg(ptr %ctx, ptr %frame, i32 {i})"
            )?;
            writeln!(
                s,
                "  %argok{i} = trunc i64 %arg{i} to i1\n  br i1 %argok{i}, label %bound{i}, label %b0\nbound{i}:\n  store i64 %arg{i}, ptr %local{i}"
            )?;
        }
        if !self.loads.is_empty() {
            writeln!(
                s,
                "  %range = call i32 @pyaot_exact_range(ptr %ctx, ptr %frame)\n  %isrange = icmp eq i32 %range, 1\n  br i1 %isrange, label %scalar0, label %b0"
            )?;
        } else {
            writeln!(s, "  br label %scalar0")?;
        }
        let mut side_exits = BTreeSet::new();
        let mut number = 0;
        for (bid, b) in fun.blocks.iter().enumerate() {
            writeln!(s, "scalar{bid}:")?;
            for ins in &b.body {
                let i = number;
                number += 1;
                let result = match &ins.expr {
                    Rhs::Immediate(x) => x.to_string(),
                    Rhs::Call(op, k, args) => {
                        for (a, r) in args.iter().enumerate() {
                            writeln!(s, "  %v{i}_{a} = load i64, ptr %s{r}")?;
                        }
                        let mut exit = false;
                        let out = match op {
                            Op::Load if self.loads.contains(&ins.dest) => abi::NONE.to_string(),
                            Op::Load => {
                                let n = self.locals[k];
                                writeln!(
                                    s,
                                    "  %read{i} = load i64, ptr %local{n}\n  %ready{i} = icmp ne i64 %read{i}, {}",
                                    abi::UNBOUND
                                )?;
                                writeln!(
                                    s,
                                    "  br i1 %ready{i}, label %loaded{i}, label %bail{i}\nloaded{i}:"
                                )?;
                                exit = true;
                                format!("%read{i}")
                            }
                            Op::Store => {
                                writeln!(s, "  store i64 %v{i}_0, ptr %local{}", self.locals[k])?;
                                abi::NONE.to_string()
                            }
                            Op::TraceLine => {
                                // Rejoin the same statement before invoking a handler.
                                // The handler may inspect or modify the interrupted frame.
                                writeln!(
                                    s,
                                    "  %signals{i} = load atomic i64, ptr @pyaot_pending_signals monotonic, align 8\n  %clear{i} = icmp eq i64 %signals{i}, 0\n  br i1 %clear{i}, label %continue{i}, label %bail{i}\ncontinue{i}:"
                                )?;
                                exit = true;
                                abi::NONE.to_string()
                            }
                            Op::Copy | Op::Iter => format!("%v{i}_0"),
                            Op::Truth => truth(s, i, false)?,
                            Op::Unary if p.names[*k as usize] == "not" => truth(s, i, true)?,
                            Op::Unary => {
                                exit = true;
                                writeln!(
                                    s,
                                    "  %exact{i} = trunc i64 %v{i}_0 to i1\n  br i1 %exact{i}, label %scalarop{i}, label %bail{i}\nscalarop{i}:"
                                )?;
                                match p.names[*k as usize].as_str() {
                                    "+" => format!("%v{i}_0"),
                                    "~" => {
                                        writeln!(s, "  %u{i} = xor i64 %v{i}_0, -2")?;
                                        format!("%u{i}")
                                    }
                                    _ => {
                                        writeln!(
                                            s,
                                            "  %safe{i} = icmp ne i64 %v{i}_0, -9223372036854775807\n  br i1 %safe{i}, label %neg{i}, label %bail{i}\nneg{i}:\n  %u{i} = sub i64 2, %v{i}_0"
                                        )?;
                                        format!("%u{i}")
                                    }
                                }
                            }
                            Op::Binary | Op::Inplace | Op::Compare => {
                                exit = true;
                                binary(s, i, &p.names[*k as usize])?
                            }
                            Op::Call1 | Op::Call2 => {
                                exit = true;
                                let (lo, hi) = if *op == Op::Call1 {
                                    ("1".to_string(), format!("%v{i}_1"))
                                } else {
                                    (format!("%v{i}_1"), format!("%v{i}_2"))
                                };
                                writeln!(
                                    s,
                                    "  %bounds{i} = and i64 {lo}, {hi}\n  %small{i} = trunc i64 %bounds{i} to i1\n  br i1 %small{i}, label %limitok{i}, label %bail{i}\nlimitok{i}:"
                                )?;
                                writeln!(
                                    s,
                                    "  store i64 {hi}, ptr %limit{}",
                                    self.calls[&ins.dest]
                                )?;
                                lo
                            }
                            Op::Next => {
                                let iter = args[0];
                                writeln!(
                                    s,
                                    "  %stop{i} = load i64, ptr %limit{iter}\n  %more{i} = icmp slt i64 %v{i}_0, %stop{i}"
                                )?;
                                writeln!(
                                    s,
                                    "  %inc{i} = add i64 %v{i}_0, 2\n  %counter{i} = select i1 %more{i}, i64 %inc{i}, i64 %v{i}_0\n  store i64 %counter{i}, ptr %s{iter}"
                                )?;
                                writeln!(
                                    s,
                                    "  %item{i} = select i1 %more{i}, i64 %v{i}_0, i64 {}",
                                    abi::END
                                )?;
                                format!("%item{i}")
                            }
                            _ => unreachable!("plan validated"),
                        };
                        if exit {
                            side_exits.insert(i);
                        }
                        out
                    }
                };
                writeln!(s, "  store i64 {result}, ptr %s{}", ins.dest)?;
            }
            match b.end.as_ref().unwrap() {
                Exit::Jump(t) => writeln!(s, "  br label %scalar{t}")?,
                Exit::Test(r, k, t, f) => writeln!(
                    s,
                    "  %sc{bid} = load i64, ptr %s{r}\n  %st{bid} = icmp eq i64 %sc{bid}, {k}\n  br i1 %st{bid}, label %scalar{t}, label %scalar{f}"
                )?,
                Exit::Return(r) => writeln!(
                    s,
                    "  %res_s{bid} = load i64, ptr %s{r}\n  ret i64 %res_s{bid}"
                )?,
                Exit::Propagate => writeln!(s, "  unreachable")?,
                _ => unreachable!("plan validated"),
            }
        }
        self.side_exit(s, c, fun, &side_exits)?;
        Ok(side_exits)
    }
    fn side_exit(
        &self,
        s: &mut String,
        c: &Code,
        fun: &Function,
        exits: &BTreeSet<usize>,
    ) -> fmt::Result {
        if exits.is_empty() {
            return Ok(());
        }
        for i in exits {
            writeln!(s, "bail{i}:\n  br label %transfer")?;
        }
        let incoming = exits
            .iter()
            .map(|i| format!("[{i}, %bail{i}]"))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(s, "transfer:\n  %operation = phi i32 {incoming}")?;
        for i in 0..c.locals.len() {
            writeln!(
                s,
                "  %saved{i} = load i64, ptr %local{i}\n  call void @pyaot_restore_local(ptr %ctx, ptr %frame, i32 {i}, i64 %saved{i})"
            )?;
        }
        // The slow frame has never executed. Its registers still contain
        // None, so overwriting them cannot lose a reference.
        for r in 0..fun.slots {
            writeln!(s, "  %saved_r{r} = load i64, ptr %s{r}")?;
            let val = if self.iterators.contains(&r) {
                writeln!(
                    s,
                    "  %end_r{r} = load i64, ptr %limit{r}\n  %restored{r} = call i64 @pyaot_range_iterator(i64 %saved_r{r}, i64 %end_r{r})"
                )?;
                format!("%restored{r}")
            } else if self.loads.contains(&r) {
                writeln!(s, "  %restored{r} = call i64 @pyaot_range_class(ptr %ctx)")?;
                format!("%restored{r}")
            } else {
                format!("%saved_r{r}")
            };
            writeln!(s, "  store i64 {val}, ptr %r{r}")?;
        }
        writeln!(s, "  switch i32 %operation, label %invalid_transfer [")?;
        for i in exits {
            writeln!(s, "    i32 {i}, label %resume{i}")?;
        }
        writeln!(s, "  ]\ninvalid_transfer:\n  unreachable")
    }
}

fn truth(s: &mut String, i: usize, invert: bool) -> Result<String, fmt::Error> {
    writeln!(
        s,
        "  %zero{i} = icmp eq i64 %v{i}_0, 1\n  %false{i} = icmp eq i64 %v{i}_0, {}\n  %none{i} = icmp eq i64 %v{i}_0, {}",
        abi::FALSE,
        abi::NONE
    )?;
    writeln!(
        s,
        "  %falsey{i} = or i1 %zero{i}, %false{i}\n  %empty{i} = or i1 %falsey{i}, %none{i}"
    )?;
    let (yes, no) = if invert {
        (abi::TRUE, abi::FALSE)
    } else {
        (abi::FALSE, abi::TRUE)
    };
    writeln!(s, "  %bool{i} = select i1 %empty{i}, i64 {yes}, i64 {no}")?;
    Ok(format!("%bool{i}"))
}

fn binary(s: &mut String, i: usize, op: &str) -> Result<String, fmt::Error> {
    writeln!(
        s,
        "  %tags{i} = and i64 %v{i}_0, %v{i}_1\n  %exact{i} = trunc i64 %tags{i} to i1\n  br i1 %exact{i}, label %scalarop{i}, label %bail{i}\nscalarop{i}:"
    )?;
    match op {
        "+" | "-" | "*" => {
            let name = match op {
                "+" => "add",
                "-" => "sub",
                _ => "mul",
            };
            writeln!(
                s,
                r#"  %left{i} = ashr i64 %v{i}_0, 1
  %right{i} = ashr i64 %v{i}_1, 1
  %left63_{i} = trunc i64 %left{i} to i63
  %right63_{i} = trunc i64 %right{i} to i63
  %checked{i} = call {{ i63, i1 }} @llvm.s{name}.with.overflow.i63(i63 %left63_{i}, i63 %right63_{i})
  %outside{i} = extractvalue {{ i63, i1 }} %checked{i}, 1
  br i1 %outside{i}, label %bail{i}, label %fits{i}
fits{i}:
  %smallres{i} = extractvalue {{ i63, i1 }} %checked{i}, 0
  %nextwide{i} = zext i63 %smallres{i} to i64
  %retag{i} = shl i64 %nextwide{i}, 1
  %calc{i} = or i64 %retag{i}, 1"#
            )?;
        }
        "&" | "|" | "^" => {
            let op = match op {
                "&" => "and",
                "|" => "or",
                _ => "xor",
            };
            writeln!(
                s,
                "  %mask{i} = {op} i64 %v{i}_0, %v{i}_1\n  %calc{i} = or i64 %mask{i}, 1"
            )?;
        }
        "//" | "%" => {
            // After untagging, the dividend can never equal INT64_MIN.
            // Truncating hardware division still needs Python floor correction.
            writeln!(
                s,
                r#"  %left{i} = ashr i64 %v{i}_0, 1
  %right{i} = ashr i64 %v{i}_1, 1
  %divzero{i} = icmp eq i64 %right{i}, 0
  br i1 %divzero{i}, label %bail{i}, label %divide{i}
divide{i}:
  %rem{i} = srem i64 %left{i}, %right{i}
  %nz{i} = icmp ne i64 %rem{i}, 0
  %signs{i} = xor i64 %left{i}, %right{i}
  %opposite{i} = icmp slt i64 %signs{i}, 0
  %adjust{i} = and i1 %nz{i}, %opposite{i}"#
            )?;
            if op == "//" {
                writeln!(
                    s,
                    r#"  %quot{i} = sdiv i64 %left{i}, %right{i}
  %down{i} = zext i1 %adjust{i} to i64
  %arith{i} = sub i64 %quot{i}, %down{i}
  %outside{i} = icmp sgt i64 %arith{i}, {}
  br i1 %outside{i}, label %bail{i}, label %fits{i}
fits{i}:"#,
                    abi::INT_MAX
                )?;
            } else {
                writeln!(
                    s,
                    "  %delta{i} = select i1 %adjust{i}, i64 %right{i}, i64 0\n  %arith{i} = add i64 %rem{i}, %delta{i}"
                )?;
            }
            writeln!(
                s,
                "  %retag{i} = shl i64 %arith{i}, 1\n  %calc{i} = or i64 %retag{i}, 1"
            )?;
        }
        _ => {
            let cmp = match op {
                "==" => "eq",
                "!=" => "ne",
                "<" => "slt",
                "<=" => "sle",
                ">" => "sgt",
                ">=" => "sge",
                _ => unreachable!(),
            };
            writeln!(
                s,
                "  %rel{i} = icmp {cmp} i64 %v{i}_0, %v{i}_1\n  %calc{i} = select i1 %rel{i}, i64 {}, i64 {}",
                abi::TRUE,
                abi::FALSE
            )?;
        }
    }
    Ok(format!("%calc{i}"))
}
