//! Each cached object addresses names, constants and functions through a
//! module-local array of indices. Only the driver defines those arrays. This
//! keeps object contents independent of import order and the other modules
//! sharing the program's intern pools. The ordinary single-object build
//! continues to pass the global indices as immediates.
use super::*;
use crate::{
    mir::{Pool, pool},
    project::sha,
};
use anyhow::{Result, ensure};
use std::collections::HashMap;

pub(super) struct Module {
    symbol: String,
    slots: HashMap<(Pool, u32), usize>,
    entries: Vec<u32>,
    first: usize,
}
pub(super) struct Plan {
    modules: Vec<Module>,
    index: Vec<usize>,
    pub(super) names: Vec<String>,
}
impl Plan {
    pub(super) fn new(program: &Program, functions: &[Function], split: bool) -> Result<Self> {
        let mut plan = Self {
            modules: vec![],
            index: vec![],
            names: vec![],
        };
        if !split {
            plan.names = (0..functions.len()).map(|i| format!("fn{i}")).collect();
            return Ok(plan);
        }
        let mut prev = None;
        for (i, (f, code)) in functions.iter().zip(&program.functions).enumerate() {
            if prev != Some(&code.module) {
                let m = program
                    .modules
                    .get(plan.modules.len())
                    .ok_or_else(|| anyhow::anyhow!("missing module"))?;
                ensure!(
                    m.entry as usize == i && m.name == code.module,
                    "non-contiguous functions in {}",
                    m.name
                );
                plan.modules.push(Module {
                    symbol: format!("py_{}", sha(m.name.as_bytes())),
                    slots: HashMap::new(),
                    entries: vec![],
                    first: i,
                });
                prev = Some(&code.module);
            }
            plan.index.push(plan.modules.len() - 1);
            let m = plan.modules.last_mut().unwrap();
            plan.names.push(format!("{}_f{}", m.symbol, i - m.first));
            for ins in f.blocks.iter().flat_map(|b| b.body.iter()) {
                if let Rhs::Call(op, k, _) = &ins.expr
                    && let Some(kind) = pool(*op)
                {
                    m.slots.entry((kind, *k)).or_insert_with(|| {
                        let i = m.entries.len();
                        m.entries.push(*k);
                        i
                    });
                }
            }
        }
        Ok(plan)
    }
    pub(super) fn define(&self, s: &mut String) -> std::fmt::Result {
        for m in &self.modules {
            if m.entries.is_empty() {
                continue;
            }
            write!(
                s,
                "@{}_ids = hidden constant [{} x i32] [",
                m.symbol,
                m.entries.len()
            )?;
            for (index, k) in m.entries.iter().enumerate() {
                if index > 0 {
                    s.push_str(", ")
                }
                write!(s, "i32 {k}")?;
            }
            writeln!(s, "], align 4")?;
        }
        Ok(())
    }
    pub(super) fn operand(
        &self,
        ir: &mut String,
        id: usize,
        i: usize,
        op: Op,
        k: u32,
    ) -> Result<String> {
        if let Some(&idx) = self.index.get(id)
            && let Some(kind) = pool(op)
        {
            let m = &self.modules[idx];
            let pos = m.slots[&(kind, k)];
            writeln!(
                ir,
                "  %id{i} = load i32, ptr getelementptr inbounds (i32, ptr @{}_ids, i64 {pos}), align 4",
                m.symbol
            )?;
            Ok(format!("%id{i}"))
        } else {
            Ok(k.to_string())
        }
    }
}
// Without a persistent cache, preserve immediate operands and split only
// large programs. A bounded function batch keeps LLVM's transient working
// set independent of the total size of the linked standard library.
const BATCH_BYTES: usize = 4 * 1024 * 1024;

impl Output {
    pub fn needs_batches(&self) -> bool {
        self.layout.bodies.len() > 1
            && self.layout.bodies.iter().map(|b| b.len()).sum::<usize>() > BATCH_BYTES * 2
    }
    pub fn partitions(&self, program: &Program, target: &str) -> Result<Vec<(String, String)>> {
        let plan = &self.layout.plan;
        ensure!(
            plan.index.is_empty() || plan.index.len() == program.functions.len(),
            "missing cache bindings"
        );
        let mut driver = self.ir[..self.layout.helpers.start].to_owned();
        for name in &plan.names {
            writeln!(driver, "declare hidden i64 @{name}(ptr, ptr, ptr, i32)")?;
        }
        let mut out = vec![("<entry>".to_string(), driver)];
        let mut header =
            format!("source_filename = \"pyaot-module\"\ntarget triple = \"{target}\"\n");
        header.push_str(&self.ir[self.layout.runtime.clone()]);
        header.push_str(&self.ir[self.layout.helpers.clone()]);
        for op in Op::ALL {
            writeln!(
                header,
                "declare i64 @{}(ptr, ptr, i32, i32{})",
                op.symbol(),
                ", ptr".repeat(op.arity())
            )?;
        }
        for (i, body) in self.layout.bodies.iter().enumerate() {
            if let Some(&index) = plan.index.get(i) {
                let m = &plan.modules[index];
                if i == m.first {
                    let mut declarations = header.clone();
                    if !m.entries.is_empty() {
                        writeln!(
                            declarations,
                            "@{}_ids = external hidden constant [{} x i32], align 4",
                            m.symbol,
                            m.entries.len()
                        )?;
                    }
                    out.push((program.functions[i].module.clone(), declarations));
                }
            } else if i == 0 || out.last().unwrap().1.len() + body.len() > BATCH_BYTES {
                out.push((format!("functions-from-{i}"), header.clone()));
            }
            let ir = &mut out.last_mut().unwrap().1;
            ir.push_str(&self.ir[body.clone()].replacen(
                "define internal i64 @",
                "define hidden i64 @",
                1,
            ));
        }
        Ok(out)
    }
}
