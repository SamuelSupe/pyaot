//! Control flow is lowered before LLVM. A failing call transfers directly to
//! its enclosing handler, so no runtime instruction pointer is required.
use anyhow::{Result, bail, ensure};
use pyaot_abi::{Op, Program};
use std::collections::BTreeSet;

#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub enum Pool {
    Name,
    Literal,
    Function,
}
pub fn pool(op: Op) -> Option<Pool> {
    Some(match op {
        Op::Load
        | Op::Store
        | Op::Delete
        | Op::Unbind
        | Op::GetAttr
        | Op::GetMethod
        | Op::SetAttr
        | Op::DelAttr
        | Op::OuterStore
        | Op::Special
        | Op::Unary
        | Op::Binary
        | Op::Inplace
        | Op::Compare
        | Op::Keyword
        | Op::TypeAlias
        | Op::ImportFrom => Pool::Name,
        Op::Constant => Pool::Literal,
        Op::Class | Op::Comprehension | Op::Function | Op::MakeThunk => Pool::Function,
        _ => return None,
    })
}

pub type Reg = u32;
pub type Label = usize;

#[derive(Debug)]
pub struct Function {
    pub blocks: Vec<Block>,
    pub slots: Reg,
}
#[derive(Debug, Default)]
pub struct Block {
    pub body: Vec<Instruction>,
    pub end: Option<Exit>,
    pub on_true: Vec<Reg>,
    pub on_false: Vec<Reg>,
}
#[derive(Debug)]
pub struct Instruction {
    pub dest: Reg,
    pub expr: Rhs,
    pub position: u32,
    pub fail: Label,
    // Loop iterators remain observable through finalizers even when the
    // body unconditionally leaves the loop.
    pub pins: Vec<Reg>,
    pub release: Vec<Reg>,
    pub unwind: Vec<Reg>,
}
#[derive(Debug)]
pub enum Rhs {
    Immediate(u64),
    Call(Op, u32, Vec<Reg>),
}
#[derive(Debug, Clone)]
pub enum Exit {
    Jump(Label),
    Test(Reg, u64, Label, Label),
    Return(Reg),
    Propagate,
    Yield(Reg, Label),
    Unreachable,
}
impl Exit {
    pub fn successors(&self) -> Vec<Label> {
        match *self {
            Self::Test(_, _, a, b) => vec![a, b],
            Self::Jump(x) | Self::Yield(_, x) => vec![x],
            _ => vec![],
        }
    }
    pub fn value(&self) -> Option<Reg> {
        match *self {
            Self::Test(x, ..) | Self::Return(x) | Self::Yield(x, _) => Some(x),
            _ => None,
        }
    }
}
impl Function {
    pub fn verify(&self, program: &Program) -> Result<()> {
        let n = self.blocks.len();
        ensure!(n >= 2, "missing entry or error exit");
        let check_reg = |r: Reg| {
            ensure!(r < self.slots, "invalid register r{r}");
            Ok(())
        };
        for (i, block) in self.blocks.iter().enumerate() {
            let Some(exit) = &block.end else {
                bail!("unterminated b{i}")
            };
            for &r in block.on_true.iter().chain(&block.on_false) {
                check_reg(r)?;
            }
            for edge in exit.successors() {
                ensure!(edge < n, "bad target b{edge}")
            }
            if let Some(r) = exit.value() {
                check_reg(r)?
            }
            for ins in &block.body {
                check_reg(ins.dest)?;
                for &r in ins.release.iter().chain(&ins.unwind).chain(&ins.pins) {
                    check_reg(r)?;
                }
                if let Rhs::Immediate(word) = ins.expr {
                    ensure!(
                        word & 1 == 1 || (word > 0 && word <= pyaot_abi::ELLIPSIS),
                        "unowned pointer or error in literal slot r{}",
                        ins.dest
                    );
                }
                ensure!(ins.fail < n, "bad exception edge");
                if let Rhs::Call(op, k, args) = &ins.expr {
                    ensure!(
                        args.len() == op.arity(),
                        "{op:?} has {} arguments",
                        args.len()
                    );
                    for &r in args {
                        check_reg(r)?;
                    }
                    if *op == Op::GetMethod {
                        ensure!(
                            args[0] != args[1] && args[1] != ins.dest,
                            "method receiver aliases input or destination"
                        );
                    }
                    match pool(*op) {
                        Some(Pool::Name) => {
                            ensure!((*k as usize) < program.names.len(), "bad symbol in {op:?}")
                        }
                        Some(Pool::Literal) => {
                            ensure!((*k as usize) < program.literals.len(), "bad constant")
                        }
                        Some(Pool::Function) => {
                            ensure!((*k as usize) < program.functions.len(), "bad function")
                        }
                        None => {}
                    }
                }
            }
        }
        Ok(())
    }

    // A temporary may stay live through a failure or across a yield. Compute a
    // fixed point on *both* kinds of edges, then release last uses on each selected edge.
    fn incoming(&self) -> Vec<BTreeSet<Reg>> {
        let mut live = vec![BTreeSet::new(); self.blocks.len()];
        loop {
            let mut changed = false;
            for (i, block) in self.blocks.iter().enumerate().rev() {
                let end = block.end.as_ref().unwrap();
                let mut here: BTreeSet<Reg> = end.value().into_iter().collect();
                for next in end.successors() {
                    here.extend(&live[next]);
                }
                for ins in block.body.iter().rev() {
                    here.remove(&ins.dest);
                    here.extend(&ins.pins);
                    if let Rhs::Call(_, _, args) = &ins.expr {
                        here.extend(args);
                        here.extend(&live[ins.fail]);
                    }
                }
                if here != live[i] {
                    live[i] = here;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        live
    }
    pub fn releases(&mut self) -> Result<()> {
        let live = self.incoming();
        // Slot 0 is the implicit return value. Its initial None may flow
        // through a shared cleanup dispatcher before a concrete return.
        ensure!(
            live[0].iter().all(|r| *r == 0),
            "MIR may use values before definition: {:?}",
            live[0]
        );
        for block in &mut self.blocks {
            let end = block.end.as_ref().unwrap();
            let mut here: BTreeSet<Reg> = end.value().into_iter().collect();
            for next in end.successors() {
                here.extend(&live[next]);
            }
            if let Exit::Test(_, _, yes, no) = end {
                block.on_true = difference(&here, &live[*yes]);
                block.on_false = difference(&here, &live[*no]);
            }
            for ins in block.body.iter_mut().rev() {
                let after = here.clone();
                here.remove(&ins.dest);
                here.extend(&ins.pins);
                if let Rhs::Call(_, _, args) = &ins.expr {
                    here.extend(args);
                    here.extend(&live[ins.fail]);
                    // Uncaught failures already drop the complete activation.
                    if ins.fail != 1 || !live[ins.fail].is_empty() {
                        ins.unwind = difference(&here, &live[ins.fail]);
                    }
                }
                let mut held = here.clone();
                held.insert(ins.dest);
                ins.release = difference(&held, &after);
            }
        }
        self.validate_releases(&live)
    }
    fn validate_releases(&self, live: &[BTreeSet<Reg>]) -> Result<()> {
        for (i, b) in self.blocks.iter().enumerate() {
            let exit = b.end.as_ref().unwrap();
            let mut after = BTreeSet::new();
            for to in exit.successors() {
                after.extend(&live[to]);
            }
            if let Exit::Yield(r, _) = exit {
                ensure!(
                    !after.contains(r),
                    "yield consumes a needed value r{r} in b{i}"
                );
            }
            if let Some(r) = exit.value() {
                after.insert(r);
            }
            if let Exit::Test(_, _, yes, no) = exit {
                ensure!(
                    b.on_true == difference(&after, &live[*yes])
                        && b.on_false == difference(&after, &live[*no]),
                    "incorrect branch release in b{i}"
                );
            }
            for ins in b.body.iter().rev() {
                let mut freed = BTreeSet::new();
                for r in &ins.release {
                    ensure!(
                        freed.insert(r) && !after.contains(r),
                        "duplicate or premature release of r{r} in b{i}"
                    );
                }
                after.remove(&ins.dest);
                after.extend(&ins.pins);
                if let Rhs::Call(_, _, args) = &ins.expr {
                    after.extend(args);
                    after.extend(&live[ins.fail]);
                    if ins.fail != 1 || !live[ins.fail].is_empty() {
                        ensure!(
                            ins.unwind == difference(&after, &live[ins.fail]),
                            "incorrect exception cleanup in b{i}"
                        );
                    }
                }
            }
            ensure!(after == live[i], "incorrect liveness for b{i}");
        }
        Ok(())
    }
}

fn difference(from: &BTreeSet<Reg>, to: &BTreeSet<Reg>) -> Vec<Reg> {
    from.iter()
        .rev()
        .filter(|r| !to.contains(r))
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn single(body: Vec<Instruction>, end: Exit) -> Function {
        Function {
            blocks: vec![
                Block {
                    body,
                    end: Some(end),
                    ..Default::default()
                },
                Block {
                    end: Some(Exit::Propagate),
                    ..Default::default()
                },
            ],
            slots: 4,
        }
    }
    fn ins(dest: u32, expr: Rhs) -> Instruction {
        Instruction {
            dest,
            expr,
            position: 0,
            fail: 1,
            pins: vec![],
            release: vec![],
            unwind: vec![],
        }
    }
    #[test]
    fn rejects_unowned_words_and_missing_arguments() {
        let p = Program::default();
        assert!(
            single(vec![ins(2, Rhs::Immediate(1024))], Exit::Return(2))
                .verify(&p)
                .is_err()
        );
        assert!(
            single(
                vec![ins(1, Rhs::Call(Op::Copy, 0, vec![]))],
                Exit::Return(1)
            )
            .verify(&p)
            .is_err()
        );
        assert!(single(vec![], Exit::Return(3)).releases().is_err());
    }
    #[test]
    fn handler_observes_value_before_failing_assignment() {
        let mut fun = single(
            vec![
                ins(1, Rhs::Immediate(5)),
                ins(2, Rhs::Call(Op::Copy, 0, vec![1])),
                ins(1, Rhs::Call(Op::Call0, 0, vec![2])),
            ],
            Exit::Return(1),
        );
        fun.blocks[1].end = Some(Exit::Return(1));
        fun.releases().unwrap();
        assert!(!fun.blocks[0].body[1].release.contains(&1));
        fun.blocks[0].body[1].release.push(1);
        assert!(fun.validate_releases(&fun.incoming()).is_err());
    }
    #[test]
    fn yield_cannot_consume_a_slot_required_on_resume() {
        let mut fun = single(vec![ins(1, Rhs::Immediate(5))], Exit::Yield(1, 1));
        fun.blocks[1].end = Some(Exit::Return(1));
        assert!(fun.releases().is_err());
    }
}
