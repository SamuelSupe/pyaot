//! Validate the Python arguments before calling the infallible library
//! builders, whose out-of-range parameters would otherwise panic.
use super::*;
use num_traits::ToPrimitive;

fn binary(kw: &Kw, name: &str, max: usize) -> Py<Vec<u8>> {
    let Some(value) = kw.get(name) else {
        return Ok(Vec::new());
    };
    let data = kdf_input(value)?;
    if data.len() > max {
        return Err(value_error(format!("maximum {name} length is {max} bytes")));
    }
    Ok(data)
}

pub(super) fn engine(vm: &mut Vm, name: &str, kw: &Kw) -> Py<(Engine, i64)> {
    let wide = name == "blake2b";
    let max = if wide {
        blake2b_simd::OUTBYTES
    } else {
        blake2s_simd::OUTBYTES
    };
    let key = binary(kw, "key", max)?;
    let salt = binary(kw, "salt", max / 4)?;
    let person = binary(kw, "person", max / 4)?;
    let mut bounded = |name: &str, default: usize, min: usize, limit: usize| -> Py<usize> {
        let Some(v) = kw.get(name) else {
            return Ok(default);
        };
        let value = vm.index(v)?;
        usize::try_from(value)
            .ok()
            .filter(|v| (min..=limit).contains(v))
            .ok_or_else(|| value_error(format!("{name} must be between {min} and {limit}")))
    };
    let size = bounded("digest_size", max, 1, max)?;
    let fanout = bounded("fanout", 1, 0, 255)? as u8;
    let depth = bounded("depth", 1, 1, 255)? as u8;
    let node_depth = bounded("node_depth", 0, 0, 255)? as u8;
    let inner = bounded("inner_size", 0, 0, max)?;
    let mut unsigned = |name: &str, limit: u64| -> Py<u64> {
        let Some(v) = kw.get(name) else { return Ok(0) };
        let number = vm.index_integer(v)?;
        if number.sign() == num_bigint::Sign::Minus {
            return Err(value_error("Cannot convert negative int"));
        }
        number
            .to_u64()
            .filter(|v| *v <= limit)
            .ok_or_else(|| overflow(format!("'{name}' is too large")))
    };
    let leaf = unsigned("leaf_size", u64::from(u32::MAX))? as u32;
    let offset = unsigned("node_offset", if wide { u64::MAX } else { (1 << 48) - 1 })?;
    let last = kw
        .get("last_node")
        .map(|v| vm.truth(v))
        .transpose()?
        .unwrap_or(false);
    macro_rules! build {
        ($lib:ident,$variant:ident) => {{
            let state = $lib::Params::new()
                .hash_length(size)
                .key(&key)
                .salt(&salt)
                .personal(&person)
                .fanout(fanout)
                .max_depth(depth)
                .max_leaf_length(leaf)
                .node_offset(offset)
                .node_depth(node_depth)
                .inner_hash_length(inner)
                .last_node(last)
                .to_state();
            (
                Engine::$variant(Box::new(state), size),
                $lib::BLOCKBYTES as i64,
            )
        }};
    }
    Ok(if wide {
        build!(blake2b_simd, Blake2b)
    } else {
        build!(blake2s_simd, Blake2s)
    })
}
