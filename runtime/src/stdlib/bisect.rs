//! The key is applied to sequence items and, only for insort, to the
//! incoming item. Never hold a list borrow across comparison or insertion.
use super::*;

impl Vm {
    pub fn bisect(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        arity(n, args, 0, 4)?;
        let [seq, needle, lo, hi, key] = named(n, args, kw, ["a", "x", "lo", "hi", "key"], 2)?;
        let (seq, needle) = (seq.unwrap(), needle.unwrap());
        let mut low = lo.map(|v| self.index(v)).transpose()?.unwrap_or(0);
        if low < 0 {
            return Err(value_error("lo must be non-negative"));
        }
        let mut high = if let Some(end) = hi.filter(|x| !x.is_none()) {
            self.index(end)?
        } else {
            self.length(seq)? as i64
        };
        let key = key.filter(|k| !k.is_none());
        let insert = n.starts_with("insort");
        let right = n.ends_with("_right");
        let target = if let Some(f) = key.filter(|_| insert) {
            self.call1(f, needle)?
        } else {
            needle.clone()
        };
        while low < high {
            let mid = low + (high - low) / 2;
            let mut item = self.get_item(seq, &V::int(mid))?;
            if let Some(f) = key {
                item = self.call1(f, &item)?;
            }
            let go_right = if right {
                !self.less(&target, &item)?
            } else {
                self.less(&item, &target)?
            };
            if go_right { low = mid + 1 } else { high = mid }
        }
        if insert {
            self.call_method(seq, "insert", &[V::int(low), needle.clone()])?;
            ok()
        } else {
            Ok(V::int(low))
        }
    }
}
