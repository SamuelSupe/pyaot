//! A tuple is produced from a set of zero-based pool offsets. Only source
//! pools and the current offsets are retained, including for product(repeat=).
use super::*;

#[derive(Clone)]
pub struct Pools {
    pub(super) name: &'static str,
    values: Vec<Vec<V>>,
    offsets: Vec<usize>,
    cycles: Vec<usize>,
    width: usize,
    done: bool,
}

impl Vm {
    pub(super) fn make_pools(&mut self, name: &str, args: &[V], kw: &Kw) -> Py<Pools> {
        let name = *TOOL_TYPES.iter().find(|&&n| n == name).unwrap();
        let mut values = Vec::new();
        let mut offsets = Vec::new();
        let mut cycles = Vec::new();
        let width;
        let done;
        if name == "product" {
            keywords(name, kw, &["repeat"])?;
            let repeat = kw
                .get("repeat")
                .map(|v| self.index(v))
                .transpose()?
                .unwrap_or(1);
            if repeat < 0 {
                return Err(value_error("repeat argument cannot be negative"));
            }
            width = args.len().checked_mul(repeat as usize).ok_or_else(memory)?;
            offsets.py_reserve_exact(width).map_err(|_| memory())?;
            if repeat != 0 {
                for arg in args {
                    values.push(self.collect_iter(arg)?)
                }
            }
            done = values.iter().any(Vec::is_empty);
            if !done {
                offsets.resize(width, 0)
            }
        } else {
            let perm = name == "permutations";
            let [items, num] = named(name, args, kw, ["iterable", "r"], if perm { 1 } else { 2 })?;
            let items = items.unwrap();
            // Combinations convert r before asking the input for an
            // iterator, while permutations first takes the snapshot.
            let count = if perm {
                None
            } else {
                Some(self.index(num.unwrap())?)
            };
            let pool = self.collect_iter(items)?;
            let n = pool.len();
            let count = if let Some(i) = count {
                i
            } else if let Some(v) = num.filter(|v| !v.is_none()) {
                if !v.storage().is_int() {
                    return Err(ty("Expected int as r"));
                }
                v.as_i64()?
            } else {
                n as i64
            };
            if count < 0 {
                return Err(value_error("r must be non-negative"));
            }
            width = count as usize;
            let reuse = name == "combinations_with_replacement";
            done = if reuse {
                width > 0 && n == 0
            } else {
                width > n
            };
            if perm {
                cycles.py_reserve_exact(width).map_err(|_| memory())?;
                if !done {
                    offsets.extend(0..n);
                    cycles.extend((0..width).map(|i| n - i));
                }
            } else {
                offsets.py_reserve_exact(width).map_err(|_| memory())?;
                if !done {
                    if reuse {
                        offsets.resize(width, 0)
                    } else {
                        offsets.extend(0..width)
                    }
                }
            }
            values.push(pool);
        }
        Ok(Pools {
            name,
            values,
            offsets,
            cycles,
            width,
            done,
        })
    }
}
impl Pools {
    pub(super) fn visit(&self, f: &mut impl FnMut(&V)) {
        self.values.iter().flatten().for_each(f)
    }
    pub(super) fn advance(&mut self) -> Option<V> {
        if self.done {
            return None;
        }
        let row = (0..self.width)
            .map(|i| self.values[i % self.values.len()][self.offsets[i]].clone())
            .collect();
        self.done = !self.bump();
        Some(V::tuple(row))
    }
    fn bump(&mut self) -> bool {
        for i in (0..self.width).rev() {
            let n = self.values[i % self.values.len()].len();
            match self.name {
                "product" => {
                    self.offsets[i] += 1;
                    if self.offsets[i] < n {
                        return true;
                    }
                    self.offsets[i] = 0;
                }
                "permutations" => {
                    self.cycles[i] -= 1;
                    if self.cycles[i] > 0 {
                        self.offsets.swap(i, n - self.cycles[i]);
                        return true;
                    }
                    self.offsets[i..].rotate_left(1);
                    self.cycles[i] = n - i;
                }
                _ => {
                    let stride = usize::from(self.name == "combinations");
                    if self.offsets[i] + 1 + stride * (self.width - 1 - i) >= n {
                        continue;
                    }
                    let start = self.offsets[i] + 1;
                    for (j, item) in self.offsets[i..].iter_mut().enumerate() {
                        *item = start + j * stride
                    }
                    return true;
                }
            }
        }
        false
    }
}
