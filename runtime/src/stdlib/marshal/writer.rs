use super::*;

enum Step {
    Value(V, usize),
    Close(u64),
    EndDict,
    CheckSet(V, usize),
}
type Orders = HashMap<u64, (V, Vec<V>)>;
fn size(n: usize) -> Py<i32> {
    i32::try_from(n).map_err(|_| value_error("object too large to marshal"))
}
fn check_set(obj: &V, len: usize) -> Py<()> {
    if obj.map()?.len() != len {
        return Err(err("RuntimeError", "set changed size during iteration"));
    }
    Ok(())
}

pub(super) fn write(vm: &mut Vm, v: &V, version: i32, allow: bool, depth: usize) -> Py<Vec<u8>> {
    encode(vm, v, version, allow, depth, &mut Orders::new())
}

// Visit containers on an explicit stack. Each set element uses a fresh
// reference table for its sort key. Cache nested set order across those passes.
fn encode(
    vm: &mut Vm,
    v: &V,
    version: i32,
    allow: bool,
    depth: usize,
    orders: &mut Orders,
) -> Py<Vec<u8>> {
    if vm.stack_exhausted() {
        return Err(too_deep());
    }
    let mut bytes = Vec::new();
    let mut seen: HashMap<u64, (i32, V)> = HashMap::new();
    let mut active = HashSet::new();
    let mut work = vec![Step::Value(v.clone(), depth)];
    while let Some(step) = work.pop() {
        let (obj, depth) = match step {
            Step::EndDict => {
                bytes.push(b'0');
                continue;
            }
            Step::Close(id) => {
                active.remove(&id);
                continue;
            }
            Step::CheckSet(s, n) => {
                check_set(&s, n)?;
                continue;
            }
            Step::Value(value, depth) => (value, depth + 1),
        };
        if depth > DEPTH {
            return Err(too_deep());
        }
        let singleton = if obj.is_none() {
            Some(b'N')
        } else if obj.identical(&V::TRUE) {
            Some(b'T')
        } else if obj.identical(&V::FALSE) {
            Some(b'F')
        } else if obj.identical(&V::ellipsis()) {
            Some(b'.')
        } else if obj.identical(&vm.classes["StopIteration"]) {
            Some(b'S')
        } else {
            None
        };
        if let Some(tag) = singleton {
            bytes.push(tag);
            continue;
        }
        if active.contains(&obj.id()) {
            return Err(too_deep());
        }
        let flag = if version >= 3 {
            if let Some((index, _)) = seen.get(&obj.id()) {
                bytes.push(b'r');
                bytes.extend(index.to_le_bytes());
                continue;
            }
            seen.insert(obj.id(), (size(seen.len())?, obj.clone()));
            REF
        } else {
            0
        };
        if matches!(
            obj.obj(),
            Some(Obj::Slice(..) | Obj::Dict(_, true) | Obj::Set(_, true))
        ) || (version < 3
            && matches!(
                obj.obj(),
                Some(Obj::List(_) | Obj::Tuple(_) | Obj::Dict(..) | Obj::Set(..))
            ))
        {
            active.insert(obj.id());
            work.push(Step::Close(obj.id()));
        }
        if let Some(n) = obj.integer() {
            integer(&mut bytes, flag, n)?;
            continue;
        }
        match obj.obj() {
            Some(Obj::Float(f)) => {
                bytes.push(flag | if version >= 2 { b'g' } else { b'f' });
                float(&mut bytes, *f, version);
            }
            Some(Obj::Complex(x, y)) => {
                bytes.push(flag | if version >= 2 { b'y' } else { b'x' });
                float(&mut bytes, *x, version);
                float(&mut bytes, *y, version);
            }
            Some(Obj::Str(s)) => {
                let intern = version >= 3
                    && vm
                        .interned
                        .borrow()
                        .get(s.as_ref())
                        .and_then(std::rc::Weak::upgrade)
                        .is_some_and(|r| V::from_rc(r).identical(&obj));
                let data = codec::encode(s, "utf-8", "surrogatepass")?;
                let ascii = version >= 4 && data.is_ascii();
                let short = ascii && data.len() <= 255;
                let tag = match (short, ascii, intern) {
                    (true, _, true) => b'Z',
                    (true, _, false) => b'z',
                    (_, true, true) => b'A',
                    (_, true, false) => b'a',
                    (_, _, true) => b't',
                    _ => b'u',
                };
                bytes.push(flag | tag);
                if short {
                    bytes.push(data.len() as u8)
                } else {
                    bytes.extend(size(data.len())?.to_le_bytes())
                }
                bytes.extend(data);
            }
            Some(Obj::Tuple(t)) => {
                if version >= 4 && t.len() <= 255 {
                    bytes.extend([flag | b')', t.len() as u8])
                } else {
                    bytes.push(flag | b'(');
                    bytes.extend(size(t.len())?.to_le_bytes())
                }
                work.extend(t.iter().rev().map(|x| Step::Value(x.clone(), depth)));
            }
            Some(Obj::List(l)) => {
                let items = l.borrow();
                bytes.push(flag | b'[');
                bytes.extend(size(items.len())?.to_le_bytes());
                work.extend(items.iter().rev().map(|x| Step::Value(x.clone(), depth)));
            }
            Some(Obj::Dict(map, frozen)) if !*frozen || version >= 6 => {
                bytes.push(flag | if *frozen { b'}' } else { b'{' });
                work.push(Step::EndDict);
                for (k, v) in map.snapshot().into_iter().rev() {
                    work.push(Step::Value(v, depth));
                    work.push(Step::Value(k, depth));
                }
            }
            Some(Obj::Set(map, frozen)) => {
                let len = map.len();
                bytes.push(flag | if *frozen { b'>' } else { b'<' });
                bytes.extend(size(len)?.to_le_bytes());
                if !orders.contains_key(&obj.id()) {
                    let mut items = Vec::new();
                    for (key, _) in map.snapshot() {
                        let sort = if len < 2 {
                            Vec::new()
                        } else {
                            encode(vm, &key, version, allow, depth, orders)?
                        };
                        check_set(&obj, len)?;
                        items.push((sort, key))
                    }
                    items.sort_by(|a, b| a.0.cmp(&b.0));
                    orders.insert(
                        obj.id(),
                        (obj.clone(), items.into_iter().map(|(_, v)| v).collect()),
                    );
                }
                let values = &orders[&obj.id()].1;
                check_set(&obj, values.len())?;
                work.push(Step::CheckSet(obj.clone(), len));
                work.extend(values.iter().rev().map(|x| Step::Value(x.clone(), depth)));
            }
            Some(Obj::Slice(a, b, c)) if version >= 5 => {
                bytes.push(flag | b':');
                for x in [c, b, a] {
                    work.push(Step::Value(x.clone(), depth))
                }
            }
            Some(Obj::Code { .. }) => return Err(code_error(allow)),
            _ => {
                let data = match bytes_data(&obj) {
                    Ok(b) => b,
                    Err(e)
                        if e.is_err("TypeError")
                            && obj.is_user()
                            && vm.special(&obj, "__buffer__")?.is_some() =>
                    {
                        bytes_data(&vm.memoryview(&obj)?)?
                    }
                    Err(e) if e.is_err("TypeError") => {
                        return Err(value_error("unmarshallable object"));
                    }
                    Err(e) => return Err(e),
                };
                bytes.push(flag | b's');
                bytes.extend(size(data.len())?.to_le_bytes());
                bytes.extend(data);
            }
        }
    }
    Ok(bytes)
}

fn integer(bytes: &mut Vec<u8>, flag: u8, n: BigInt) -> Py<()> {
    if let Some(x) = n.to_i32() {
        bytes.push(flag | b'i');
        bytes.extend(x.to_le_bytes());
        return Ok(());
    }
    let total = size(n.bits().div_ceil(15) as usize)?;
    bytes.push(flag | b'l');
    bytes.extend(if n.is_negative() { -total } else { total }.to_le_bytes());
    let mut acc = 0u32;
    let mut bits = 0;
    for b in n.magnitude().to_bytes_le() {
        acc |= u32::from(b) << bits;
        bits += 8;
        if bits >= 15 {
            bytes.extend(((acc & 0x7fff) as u16).to_le_bytes());
            bits -= 15;
            acc >>= 15;
        }
    }
    if acc != 0 {
        bytes.extend((acc as u16).to_le_bytes())
    }
    Ok(())
}
fn float(bytes: &mut Vec<u8>, f: f64, version: i32) {
    if version >= 2 {
        bytes.extend(f.to_le_bytes())
    } else {
        let text = convert::general(f, 17, false, false);
        bytes.push(text.len() as u8);
        bytes.extend(text.bytes())
    }
}
