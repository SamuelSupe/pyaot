//! Native runtime for pyaot. There is no bytecode, interpreter or evaluator.
#![deny(unsafe_op_in_unsafe_fn)]
mod allocations;
mod buffer;
mod builtins;
mod call;
mod capacity;
use capacity::PyReserve;
mod closure;
mod codec;
mod compare;
mod convert;
mod core;
mod fault;
mod ffi;
mod fields;
mod files;
mod frame;
mod gc;
mod indexed_text;
mod iter;
mod locals;
mod mapping;
mod methods;
mod modules;
mod numeric;
mod object;
mod sequence;
mod templates;
mod tracing;
mod value;
use indexed_text::IndexedText;
mod descriptors;
mod generator;
mod signals;
mod stdlib;
mod tasks;
mod textio;

use core::Vm;
use fault::{
    Fault, attr_error, err, index_error, os_error, overflow, ty, unsupported, value_error,
};
use frame::{Frame, Native};
use indexmap::IndexMap;
use num_bigint::BigInt;
use num_traits::{FromPrimitive, One, Signed, ToPrimitive, Zero};
use pyaot_abi as abi;
use pyaot_unicode::text as pytext;
use std::{
    cell::{Cell, RefCell},
    cmp::Ordering,
    collections::{HashMap, HashSet},
    rc::Rc,
};
use value::{
    Access, Activation, Class, Env, Function, Generator, IteratorState, Key, Map, Obj, Stream, V,
    View,
};
type Py<T = V> = Result<T, V>;
mod keywords;
use keywords::Kw;

fn ok() -> Py {
    Ok(V::NONE)
}
fn arity(name: &str, args: &[V], min: usize, max: usize) -> Py<()> {
    if (min..=max).contains(&args.len()) {
        return Ok(());
    }
    let count = if min == max {
        format!("exactly {min}")
    } else if args.len() < min {
        format!("at least {min}")
    } else {
        format!("at most {max}")
    };
    Err(ty(format!(
        "{name}() takes {count} arguments ({} given)",
        args.len()
    )))
}
fn no_kw(name: &str, kw: &Kw) -> Py<()> {
    if let Some((n, _)) = kw.first() {
        return Err(ty(format!(
            "{name}() got an unexpected keyword argument '{n}'"
        )));
    }
    Ok(())
}
fn keywords(name: &str, kw: &Kw, allowed: &[&str]) -> Py<()> {
    for key in kw.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(ty(format!(
                "{name}() got an unexpected keyword argument '{key}'"
            )));
        }
    }
    Ok(())
}

// Bind named native arguments without silently ignoring duplicate values.
fn named<'a, const N: usize>(
    op: &str,
    args: &'a [V],
    kw: &'a Kw,
    names: [&str; N],
    required: usize,
) -> Py<[Option<&'a V>; N]> {
    arity(op, args, 0, N)?;
    keywords(op, kw, &names)?;
    let mut result = [None; N];
    for (i, n) in names.iter().enumerate() {
        if i < args.len() && kw.contains_key(*n) {
            return Err(ty(format!("{op}() got multiple values for argument '{n}'")));
        }
        result[i] = args.get(i).or_else(|| kw.get(*n));
        if result[i].is_none() && i < required {
            return Err(ty(format!("{op}() missing required argument '{n}'")));
        }
    }
    Ok(result)
}
