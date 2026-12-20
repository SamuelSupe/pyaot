//! Preserve first-use order without tying introspection to optimized block
//! order. Compiler-generated UTF-8 strings and control flags are not literals.
use super::*;

impl Lower<'_> {
    pub(super) fn note_literal(&mut self, id: u32) {
        if self.seen_constants.insert(id) {
            self.code.constants.push(abi::SourceConstant::Literal(id));
        }
    }

    pub(super) fn note_none(&mut self) {
        let id = self.unit.literal(Literal::None);
        self.note_literal(id);
    }

    pub(super) fn resolve_references(&mut self) {
        let scope = &mut self.code;
        let fast = matches!(scope.scope, Scope::Function | Scope::Comprehension);
        let mut locals = BTreeSet::new();
        let mut globals = BTreeSet::new();
        let mut attributes = BTreeSet::new();
        let mut names = BTreeSet::new();
        for &(op, id) in &self.references {
            let name = &self.unit.program.names[id as usize];
            if matches!(op, Op::Load | Op::Store | Op::Delete) {
                if fast && scope.locals.binary_search(name).is_ok() {
                    if locals.insert(id) {
                        scope.local_order.push(id)
                    }
                    continue;
                }
                if scope.freevars.binary_search(name).is_ok() {
                    continue;
                }
                if op == Op::Load && globals.insert(id) {
                    scope.global_reads.push(id);
                }
            } else if matches!(op, Op::GetAttr | Op::GetMethod) && attributes.insert(id) {
                scope.attr_reads.push(id);
            }
            if names.insert(id) {
                scope.names.push(id);
            }
        }
    }
}
