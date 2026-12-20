//! Child bodies are complete by the time their parent is sealed. Propagate
//! free names one lexical scope at a time, including through unused levels.
//! A class contributes only the implicit class and namespace cells.
use super::*;

impl Lower<'_> {
    pub(super) fn resolve_captures(&mut self) {
        if self.code.scope == Scope::Module {
            return;
        }
        let mut direct = BTreeSet::new();
        let mut requested = BTreeSet::new();
        for instruction in self.blocks.iter().flat_map(|block| &block.body) {
            let Rhs::Call(op, id, _) = &instruction.expr else {
                continue;
            };
            match op {
                Op::Load | Op::OuterStore => {
                    let name = self.unit.program.names[*id as usize].clone();
                    if name == "super" && self.code.scope != Scope::Class {
                        direct.insert("__class__".to_string());
                    }
                    direct.insert(name);
                }
                Op::Function | Op::Class | Op::Comprehension | Op::MakeThunk => {
                    requested.extend(
                        self.unit.program.functions[*id as usize]
                            .freevars
                            .iter()
                            .cloned(),
                    );
                }
                _ => {}
            }
        }
        let mut cells = BTreeSet::new();
        let mut free: BTreeSet<_> = self.code.nonlocals.iter().cloned().collect();
        let local = |name: &String| self.code.locals.binary_search(name).is_ok();
        for name in direct {
            // An inlined comprehension cannot read the implicit cells itself,
            // but a nested lambda may request them through this scope.
            if self.inline_class && matches!(name.as_str(), "__class__" | "__classdict__") {
                continue;
            }
            if self.outer.contains(&name) && !local(&name) && !self.code.globals.contains(&name) {
                free.insert(name);
            }
        }
        for name in requested {
            let binds = if self.code.scope == Scope::Class {
                matches!(name.as_str(), "__class__" | "__classdict__")
            } else {
                local(&name)
            };
            if binds {
                cells.insert(name);
            } else if self.outer.contains(&name) {
                free.insert(name);
            }
        }
        // CPython orders argument cells by parameter number, then other cells
        // by name. Free variable tuples have lexical name order.
        for name in self.code.signature.parameters() {
            if cells.remove(name) {
                self.code.cellvars.push(name.clone());
            }
        }
        self.code.cellvars.extend(cells);
        self.code.freevars = free.into_iter().collect();
    }
}
