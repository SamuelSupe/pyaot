//! Python's legacy text encodings, shared by the source loader and runtime.
//! These functions are independent of the runtime's object and error types.
mod cjk;
mod extended;
mod stateful;
pub use extended::{encode_pair, pair_start};
pub use stateful::{State, Step, initial, stateful};
mod tables;
pub use cjk::{Unit, encode, is_cjk};
pub use tables::{legacy as lookup, single};

pub fn unit(name: &str, data: &[u8]) -> Unit {
    if let Some(table) = single(name) {
        let Some(&byte) = data.first() else {
            return Unit::Incomplete;
        };
        let at = 2 * byte as usize;
        let cp = u16::from_le_bytes([table[at], table[at + 1]]);
        if cp == 0xfffe {
            return Unit::Invalid;
        }
        return char::from_u32(cp.into()).map_or(Unit::Invalid, |ch| Unit::Char(ch, 1));
    }
    cjk::unit(name, data)
}
/// Decode a coding-cookie source. On failure report the original byte offset.
pub fn source(name: &str, data: &[u8]) -> Result<String, usize> {
    let mut text = String::with_capacity(data.len());
    let mut i = 0;
    let mut state = State(initial(name, false));
    while i < data.len() {
        let part = if stateful(name) {
            state.read(name, &data[i..])
        } else {
            Step::Text(unit(name, &data[i..]))
        };
        let unit = match part {
            Step::Text(unit) => unit,
            Step::Switch(n) => {
                i += n;
                continue;
            }
            Step::Error(_) => return Err(i),
        };
        match unit {
            Unit::Char(ch, size) => {
                text.push(ch);
                i += size
            }
            Unit::Pair(a, b, size) => {
                text.push(a);
                text.push(b);
                i += size
            }
            _ => return Err(i),
        }
    }
    Ok(text)
}
