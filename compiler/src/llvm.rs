mod partition;
use crate::mir::{Exit, Function, Rhs};
use pyaot_abi::{FALSE, Op, Program, START, TRUE};
use std::{collections::BTreeSet, fmt::Write};

#[derive(Clone, Copy, serde::Serialize)]
pub struct Options {
    pub slots: bool,
    pub integer: bool,
    pub scalar: bool,
    pub range: bool,
}
pub struct Output {
    pub decisions: Vec<serde_json::Value>,
    pub ir: String,
    pub guards: usize,
    layout: Layout,
}
struct Layout {
    plan: partition::Plan,
    runtime: std::ops::Range<usize>,
    helpers: std::ops::Range<usize>,
    bodies: Vec<std::ops::Range<usize>>,
}
pub fn emit(
    program: &Program,
    functions: &[Function],
    target: &str,
    optimize: Options,
    split: bool,
) -> anyhow::Result<Output> {
    let plan = partition::Plan::new(program, functions, split)?;
    let info = program.encode_metadata().map_err(anyhow::Error::msg)?;
    let mut ir = format!("source_filename = \"pyaot-program\"\ntarget triple = \"{target}\"\n");
    write!(ir, "@info = private constant [{} x i8] c\"", info.len())?;
    // Avoid a short-lived String allocation for every byte in a large program.
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    ir.reserve(info.len() * 3);
    for &b in &info {
        ir.push('\\');
        ir.push(char::from(HEX[(b >> 4) as usize]));
        ir.push(char::from(HEX[(b & 15) as usize]));
    }
    writeln!(ir, "\", section \".pyaot.meta\", align 1")?;
    writeln!(
        ir,
        "@entries = private constant [{} x ptr] [{}]",
        functions.len(),
        plan.names
            .iter()
            .map(|n| format!("ptr @{n}"))
            .collect::<Vec<_>>()
            .join(", ")
    )?;
    plan.define(&mut ir)?;
    let runtime_start = ir.len();
    writeln!(
        ir,
        r#"declare i32 @{START}(i32, ptr, ptr, i64, ptr, i64)
declare void @pyaot_store(ptr, i64)
declare i64 @pyaot_take(ptr)
declare void @pyaot_suspend(ptr, i32)
declare {{ i63, i1 }} @llvm.sadd.with.overflow.i63(i63, i63)
declare {{ i63, i1 }} @llvm.ssub.with.overflow.i63(i63, i63)
declare {{ i63, i1 }} @llvm.smul.with.overflow.i63(i63, i63)"#
    )?;
    let runtime_end = ir.len();
    writeln!(
        ir,
        r#"define i32 @main(i32 %argc, ptr %argv) {{
  %status = call i32 @{START}(i32 %argc, ptr %argv, ptr @info, i64 {}, ptr @entries, i64 {})
  ret i32 %status
}}"#,
        info.len(),
        functions.len()
    )?;
    let entry_end = ir.len();
    ir.push_str(crate::scalar::DECLARATIONS);
    let assign = if optimize.slots {
        ir.push_str(
            r#"
define internal void @assign(ptr %slot, i64 %value) alwaysinline {
entry:
  %old = load i64, ptr %slot
  %tag = trunc i64 %old to i1
  %singleton = icmp ule i64 %old, 14
  %plain = or i1 %tag, %singleton
  br i1 %plain, label %direct, label %drop
direct:
  store i64 %value, ptr %slot
  ret void
drop:
  call void @pyaot_store(ptr %slot, i64 %value)
  ret void
}
"#,
        );
        "assign"
    } else {
        "pyaot_store"
    };
    let mut layout = Layout {
        plan,
        runtime: runtime_start..runtime_end,
        helpers: entry_end..ir.len(),
        bodies: vec![],
    };
    let mut decisions = vec![];
    let mut ops = BTreeSet::new();
    let mut guards = 0;
    for (id, fun) in functions.iter().enumerate() {
        let body_start = ir.len();
        let symbol = &layout.plan.names[id];
        writeln!(
            ir,
            "\ndefine internal i64 @{symbol}(ptr %ctx, ptr %frame, ptr %regs, i32 %pc) {{\nentry:"
        )?;
        for r in 0..fun.slots {
            writeln!(
                ir,
                "  %r{r} = getelementptr inbounds i64, ptr %regs, i64 {r}"
            )?;
        }
        let resume: BTreeSet<_> = fun
            .blocks
            .iter()
            .filter_map(|b| match b.end {
                Some(Exit::Yield(_, x)) => Some(x),
                _ => None,
            })
            .collect();
        let code = &program.functions[id];
        let mut transfers = BTreeSet::new();
        let plan = if optimize.scalar {
            crate::scalar::Plan::analyze(program, code, fun, optimize.range)
        } else {
            Err("disabled")
        };
        let mut details =
            serde_json::json!({"id":id,"module":code.module,"function":code.qualname});
        let guard_start = guards;
        if let Ok(plan) = plan {
            details["scalar"] = serde_json::json!(true);
            details["virtual_ranges"] = serde_json::json!(plan.range_count());
            transfers = plan.emit(&mut ir, code, program, fun)?;
            details["side_exits"] = serde_json::json!(transfers.len());
        } else if resume.is_empty() {
            details["scalar"] = serde_json::json!(false);
            details["reason"] = serde_json::json!(plan.err().unwrap());
            writeln!(ir, "  br label %b0")?
        } else {
            writeln!(ir, "  switch i32 %pc, label %b0 [")?;
            for b in resume {
                writeln!(ir, "    i32 {b}, label %b{b}")?;
            }
            writeln!(ir, "  ]")?;
        }
        let mut number = 0;
        let mut moves = 0;
        for (index, b) in fun.blocks.iter().enumerate() {
            writeln!(ir, "b{index}:")?;
            for ins in &b.body {
                let i = number;
                number += 1;
                if transfers.contains(&i) {
                    writeln!(ir, "  br label %resume{i}\nresume{i}:")?;
                }
                // A last-use copy of an owned value can transfer its count.
                // No user code, allocation or exception may intervene.
                if optimize.slots
                    && let Rhs::Call(Op::Copy, _, a) = &ins.expr
                    && ins.release.contains(&a[0])
                {
                    let src = a[0];
                    writeln!(
                        ir,
                        "  %move{i} = load i64, ptr %r{src}\n  store i64 2, ptr %r{src}"
                    )?;
                    writeln!(
                        ir,
                        "  call void @{assign}(ptr %r{}, i64 %move{i})",
                        ins.dest
                    )?;
                    for &r in &ins.release {
                        if r != src {
                            writeln!(ir, "  call void @{assign}(ptr %r{r}, i64 2)")?;
                        }
                    }
                    moves += 1;
                    continue;
                }
                let val = match &ins.expr {
                    Rhs::Immediate(c) => c.to_string(),
                    Rhs::Call(op, imm, args) => {
                        ops.insert(*op);
                        let fast = if optimize.integer
                            && matches!(op, Op::Binary | Op::Compare | Op::Inplace)
                        {
                            let symbol = &program.names[*imm as usize];
                            fast_integer(&mut ir, i, args[0], args[1], symbol)?
                        } else {
                            false
                        };
                        guards += fast as usize;
                        let fn_name = op.symbol();
                        let imm = layout.plan.operand(&mut ir, id, i, *op, *imm)?;
                        let params = args
                            .iter()
                            .map(|r| format!(", ptr %r{r}"))
                            .collect::<String>();
                        writeln!(
                            ir,
                            "  %call{i} = call i64 @{fn_name}(ptr %ctx, ptr %frame, i32 {imm}, i32 {}{params})",
                            ins.position
                        )?;
                        writeln!(ir, "  %err{i} = icmp eq i64 %call{i}, 0")?;
                        if ins.unwind.is_empty() {
                            writeln!(ir, "  br i1 %err{i}, label %b{}, label %ok{i}", ins.fail)?;
                        } else {
                            writeln!(
                                ir,
                                "  br i1 %err{i}, label %unwind{i}, label %ok{i}\nunwind{i}:"
                            )?;
                            release(&mut ir, assign, &ins.unwind)?;
                            writeln!(ir, "  br label %b{}", ins.fail)?;
                        }
                        writeln!(ir, "ok{i}:")?;
                        if fast {
                            writeln!(
                                ir,
                                "  br label %join{i}\njoin{i}:\n  %phi{i} = phi i64 [%call{i}, %ok{i}], [%fast{i}, %direct{i}]"
                            )?;
                            format!("%phi{i}")
                        } else {
                            format!("%call{i}")
                        }
                    }
                };
                writeln!(ir, "  call void @{assign}(ptr %r{}, i64 {val})", ins.dest)?;
                for r in &ins.release {
                    writeln!(ir, "  call void @{assign}(ptr %r{r}, i64 2)")?;
                }
            }
            match *b.end.as_ref().unwrap() {
                Exit::Jump(x) => writeln!(ir, "  br label %b{x}")?,
                Exit::Test(r, k, t, f) => {
                    writeln!(
                        ir,
                        "  %v{index} = load i64, ptr %r{r}\n  %test{index} = icmp eq i64 %v{index}, {k}"
                    )?;
                    if b.on_true == b.on_false {
                        release(&mut ir, assign, &b.on_true)?;
                        writeln!(ir, "  br i1 %test{index}, label %b{t}, label %b{f}")?;
                    } else {
                        writeln!(
                            ir,
                            "  br i1 %test{index}, label %yes{index}, label %no{index}\nyes{index}:"
                        )?;
                        release(&mut ir, assign, &b.on_true)?;
                        writeln!(ir, "  br label %b{t}\nno{index}:")?;
                        release(&mut ir, assign, &b.on_false)?;
                        writeln!(ir, "  br label %b{f}")?;
                    }
                }
                Exit::Return(r) | Exit::Yield(r, _) => {
                    if let Some(Exit::Yield(_, pc)) = b.end {
                        writeln!(ir, "  call void @pyaot_suspend(ptr %frame, i32 {pc})")?;
                    }
                    writeln!(
                        ir,
                        "  %out{index} = call i64 @pyaot_take(ptr %r{r})\n  ret i64 %out{index}"
                    )?
                }
                Exit::Propagate => writeln!(ir, "  ret i64 0")?,
                Exit::Unreachable => writeln!(ir, "  unreachable")?,
            }
        }
        details["elided_copies"] = serde_json::json!(moves);
        details["integer_guards"] = serde_json::json!(guards - guard_start);
        decisions.push(details);
        writeln!(ir, "}}")?;
        layout.bodies.push(body_start..ir.len());
    }
    for op in ops {
        writeln!(
            ir,
            "declare i64 @{}(ptr, ptr, i32, i32{})",
            op.symbol(),
            ", ptr".repeat(op.arity())
        )?;
    }
    Ok(Output {
        ir,
        guards,
        decisions,
        layout,
    })
}

fn release(ir: &mut String, assign: &str, slots: &[u32]) -> std::fmt::Result {
    for r in slots {
        writeln!(ir, "  call void @{assign}(ptr %r{r}, i64 2)")?;
    }
    Ok(())
}

// Only exact, immediate integers have bit zero set. The signed i63 intrinsic
// detects overflow *before* retagging; the cold path reuses the original values.
fn fast_integer(
    s: &mut String,
    i: usize,
    a: u32,
    b: u32,
    op: &str,
) -> Result<bool, std::fmt::Error> {
    let (calc, cmp) = match op {
        "+" => ("add", ""),
        "-" => ("sub", ""),
        "*" => ("mul", ""),
        "==" => ("", "eq"),
        "!=" => ("", "ne"),
        "<" => ("", "slt"),
        "<=" => ("", "sle"),
        ">" => ("", "sgt"),
        ">=" => ("", "sge"),
        _ => return Ok(false),
    };
    writeln!(
        s,
        r#"  %x{i} = load i64, ptr %r{a}
  %y{i} = load i64, ptr %r{b}
  %tag{i} = and i64 %x{i}, %y{i}
  %both{i} = trunc i64 %tag{i} to i1
  br i1 %both{i}, label %ints{i}, label %slow{i}
ints{i}:"#
    )?;
    if cmp.is_empty() {
        writeln!(
            s,
            r#"  %ax{i} = lshr i64 %x{i}, 1
  %ay{i} = lshr i64 %y{i}, 1
  %lhs{i} = trunc i64 %ax{i} to i63
  %rhs{i} = trunc i64 %ay{i} to i63
  %pair{i} = call {{ i63, i1 }} @llvm.s{calc}.with.overflow.i63(i63 %lhs{i}, i63 %rhs{i})
  %ov{i} = extractvalue {{ i63, i1 }} %pair{i}, 1
  br i1 %ov{i}, label %slow{i}, label %direct{i}
direct{i}:
  %res{i} = extractvalue {{ i63, i1 }} %pair{i}, 0
  %wide{i} = zext i63 %res{i} to i64
  %shift{i} = shl i64 %wide{i}, 1
  %fast{i} = or i64 %shift{i}, 1"#
        )?;
    } else {
        writeln!(
            s,
            "  br label %direct{i}\ndirect{i}:\n  %cond{i} = icmp {cmp} i64 %x{i}, %y{i}\n  %fast{i} = select i1 %cond{i}, i64 {TRUE}, i64 {FALSE}"
        )?;
    }
    writeln!(s, "  br label %join{i}\nslow{i}:")?;
    Ok(true)
}
