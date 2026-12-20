//! MT19937 engine for the AOT-compiled random module.
//! This is a reproducible simulation PRNG, never a source of security tokens.
use super::*;

pub const METHODS: &str = "seed random getrandbits getstate setstate";
const N: usize = 624;
pub struct Mt {
    words: [u32; N],
    pos: usize,
}
impl Mt {
    fn seeded(key: &[u32]) -> Self {
        let mut w = [0u32; N];
        w[0] = 19650218;
        for i in 1..N {
            let v = w[i - 1] ^ (w[i - 1] >> 30);
            w[i] = 1812433253u32.wrapping_mul(v).wrapping_add(i as u32);
        }
        let mut i = 1;
        let mut j = 0;
        for _ in 0..N.max(key.len()) {
            let v = w[i - 1] ^ (w[i - 1] >> 30);
            w[i] = (w[i] ^ v.wrapping_mul(1664525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            if i == N {
                w[0] = w[N - 1];
                i = 1
            }
            j = (j + 1) % key.len();
        }
        for _ in 0..N - 1 {
            let v = w[i - 1] ^ (w[i - 1] >> 30);
            w[i] = (w[i] ^ v.wrapping_mul(1566083941)).wrapping_sub(i as u32);
            i += 1;
            if i == N {
                w[0] = w[N - 1];
                i = 1
            }
        }
        w[0] = 1 << 31;
        Self { words: w, pos: N }
    }
    fn next(&mut self) -> u32 {
        if self.pos == N {
            for i in 0..N {
                let bits = (self.words[i] & 0x8000_0000) | (self.words[(i + 1) % N] & 0x7fff_ffff);
                self.words[i] = self.words[(i + 397) % N]
                    ^ (bits >> 1)
                    ^ if bits & 1 == 1 { 0x9908_b0df } else { 0 };
            }
            self.pos = 0;
        }
        let mut n = self.words[self.pos];
        self.pos += 1;
        n ^= n >> 11;
        n ^= (n << 7) & 0x9d2c_5680;
        n ^= (n << 15) & 0xefc6_0000;
        n ^ (n >> 18)
    }
    fn real(&mut self) -> f64 {
        let a = (self.next() >> 5) as u64;
        let b = (self.next() >> 6) as u64;
        ((a << 26) | b) as f64 / 9007199254740992.0
    }
    fn bits(&mut self, n: usize) -> Py<BigInt> {
        // Reserve before advancing the generator. Bound this single temporary
        // to 512 MiB to keep very large widths from exhausting an overcommitting host.
        if n > 1usize << 32 {
            return Err(err("MemoryError", "requested random buffer is too large"));
        }
        let mut words = Vec::new();
        words
            .py_reserve_exact(n.div_ceil(32))
            .map_err(|_| err("MemoryError", "cannot allocate random buffer"))?;
        for start in (0..n).step_by(32) {
            let keep = (n - start).min(32);
            words.push(self.next() >> (32 - keep));
        }
        Ok(BigInt::new(num_bigint::Sign::Plus, words))
    }
}
fn entropy() -> [u32; 4] {
    use std::hash::{BuildHasher, RandomState};
    let state = RandomState::new();
    [0u8, 1, 2, 3].map(|n| state.hash_one(n) as u32)
}
pub fn generator() -> V {
    V::new(Obj::Random(Box::new(RefCell::new(Mt::seeded(&entropy())))))
}
impl Vm {
    fn seed_words(&mut self, v: &V) -> Py<Vec<u32>> {
        if v.is_none() {
            let data = self.os_builtin("os.urandom", &[V::int(4 * N as i64)], &Kw::new())?;
            let bytes = methods::binary::bytes_data(&data)?;
            return Ok(bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&b| u32::from_ne_bytes(b))
                .collect());
        }
        let mut words = if let Some(i) = v.integer() {
            i.to_u32_digits().1
        } else {
            BigInt::from(self.hash_value(v)? as u64).to_u32_digits().1
        };
        if words.is_empty() {
            words.push(0)
        }
        Ok(words)
    }
    pub fn random_method(&mut self, obj: &V, n: &str, args: &[V], kw: &Kw) -> Py {
        let Some(Obj::Random(rng)) = obj.obj() else {
            return Err(ty("expected a Random instance"));
        };
        no_kw(n, kw)?;
        match n {
            "seed" => {
                arity(n, args, 0, 1)?;
                let words = self.seed_words(args.first().unwrap_or(&V::NONE))?;
                rng.replace(Mt::seeded(&words));
                ok()
            }
            "getstate" => {
                arity(n, args, 0, 0)?;
                let r = rng.borrow();
                let words = r
                    .words
                    .iter()
                    .copied()
                    .chain(std::iter::once(r.pos as u32))
                    .map(|n| V::int(n.into()))
                    .collect();
                Ok(V::tuple(words))
            }
            "setstate" => {
                arity(n, args, 1, 1)?;
                let Some(Obj::Tuple(words)) = args[0].storage().obj() else {
                    return Err(ty("state vector must be a tuple"));
                };
                if words.len() != N + 1 {
                    return Err(value_error("state vector is the wrong size"));
                }
                let pos = words[N].as_i64()? as usize;
                if pos > N {
                    return Err(value_error("invalid state"));
                }
                let mut mt = Mt { words: [0; N], pos };
                for (slot, v) in mt.words.iter_mut().zip(words) {
                    *slot = v
                        .as_i64()?
                        .try_into()
                        .map_err(|_| value_error("invalid state"))?;
                }
                rng.replace(mt);
                ok()
            }
            "random" => {
                arity(n, args, 0, 0)?;
                Ok(V::float(rng.borrow_mut().real()))
            }
            "getrandbits" => {
                arity(n, args, 1, 1)?;
                let width = self.index_integer(&args[0])?;
                if width.is_negative() {
                    return Err(value_error("number of bits must be non-negative"));
                }
                let width = width
                    .to_usize()
                    .ok_or_else(|| overflow("number of bits is too large"))?;
                rng.borrow_mut().bits(width).map(V::big)
            }
            _ => Err(unsupported(format!("random.{n}"))),
        }
    }
}
