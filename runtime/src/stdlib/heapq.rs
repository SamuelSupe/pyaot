//! Heap operations use only the less-than protocol. Compare cloned handles so
//! a callback may resize or otherwise mutate the list while we run Python code.
use super::*;

struct Heap<'a> {
    data: &'a RefCell<Vec<V>>,
    max: bool,
}

impl Heap<'_> {
    fn before(&self, vm: &mut Vm, a: &V, b: &V) -> Py<bool> {
        if self.max {
            vm.less(b, a)
        } else {
            vm.less(a, b)
        }
    }

    fn precedes(&self, vm: &mut Vm, a: usize, b: usize, len: usize) -> Py<bool> {
        let (x, y) = {
            let xs = self.data.borrow();
            (xs[a].clone(), xs[b].clone())
        };
        let result = self.before(vm, &x, &y)?;
        if self.data.borrow().len() != len {
            return Err(err("RuntimeError", "list changed size during iteration"));
        }
        Ok(result)
    }

    fn rise(&self, vm: &mut Vm, start: usize, mut pos: usize) -> Py {
        let len = self.data.borrow().len();
        while pos > start {
            let parent = (pos - 1) / 2;
            if !self.precedes(vm, pos, parent, len)? {
                break;
            }
            self.data.borrow_mut().swap(pos, parent);
            pos = parent;
        }
        ok()
    }

    // Promote the smaller child to the root, then place the original root
    // along this path. A tie selects the right child, including for max heaps.
    fn sink(&self, vm: &mut Vm, start: usize) -> Py {
        let len = self.data.borrow().len();
        let mut pos = start;
        while pos < len / 2 {
            let mut child = pos * 2 + 1;
            if child + 1 < len && !self.precedes(vm, child, child + 1, len)? {
                child += 1;
            }
            self.data.borrow_mut().swap(pos, child);
            pos = child;
        }
        self.rise(vm, start, pos)
    }

    fn replace(&self, vm: &mut Vm, item: V) -> Py {
        let previous = {
            let mut xs = self.data.borrow_mut();
            let root = xs
                .first_mut()
                .ok_or_else(|| index_error("index out of range"))?;
            std::mem::replace(root, item)
        };
        self.sink(vm, 0)?;
        Ok(previous)
    }
}

pub fn call(vm: &mut Vm, name: &str, args: &[V], kw: &Kw) -> Py {
    let op = name.strip_suffix("_max").unwrap_or(name);
    let count = if matches!(op, "heapify" | "heappop") {
        1
    } else {
        2
    };
    no_kw(name, kw)?;
    arity(name, args, count, count)?;
    let heap = Heap {
        data: args[0].storage().as_list()?,
        max: name.ends_with("_max"),
    };
    let len = heap.data.borrow().len();
    match op {
        "heapify" => {
            for i in (0..len / 2).rev() {
                heap.sink(vm, i)?;
            }
            ok()
        }
        "heappush" => {
            heap.data.borrow_mut().push(args[1].clone());
            heap.rise(vm, 0, len)
        }
        "heappop" => {
            let tail = heap
                .data
                .borrow_mut()
                .pop()
                .ok_or_else(|| index_error("index out of range"))?;
            if len == 1 {
                Ok(tail)
            } else {
                heap.replace(vm, tail)
            }
        }
        "heappushpop" => {
            let first = heap.data.borrow().first().cloned();
            if let Some(first) = first
                && heap.before(vm, &first, &args[1])?
            {
                heap.replace(vm, args[1].clone())
            } else {
                Ok(args[1].clone())
            }
        }
        "heapreplace" => heap.replace(vm, args[1].clone()),
        _ => Err(ty("unknown heap operation")),
    }
}
