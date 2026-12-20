use super::*;
use num_bigint::Sign;

pub(super) enum Input {
    Bytes(Vec<u8>, usize),
    File(V),
}
fn eof() -> V {
    err("EOFError", "marshal data too short")
}
fn invalid() -> V {
    value_error("bad marshal data (invalid reference)")
}
fn bad_size() -> V {
    value_error("bad marshal data (size out of range)")
}

impl Input {
    // Never reserve space from a length field until those bytes are present.
    // A file may contain another record immediately after this one.
    fn get(&mut self, vm: &mut Vm, n: usize) -> Py<Vec<u8>> {
        match self {
            Self::Bytes(b, pos) => {
                let end = pos.checked_add(n).ok_or_else(bad_size)?;
                let part = b.get(*pos..end).ok_or_else(eof)?;
                *pos = end;
                Ok(part.to_vec())
            }
            Self::File(file) => {
                let mut out = Vec::new();
                while out.len() < n {
                    let take = (n - out.len()).min(64 * 1024);
                    let part = V::bytearray(vec![0; take]);
                    let count = vm.call_method(file, "readinto", std::slice::from_ref(&part))?;
                    let got = vm.index(&count)?;
                    if got < 0 || got as usize > take {
                        return Err(value_error("readinto() returned invalid length"));
                    }
                    if got == 0 {
                        return Err(eof());
                    }
                    let data = bytes_data(&part)?;
                    out.extend_from_slice(data.get(..got as usize).ok_or_else(eof)?);
                }
                Ok(out)
            }
        }
    }
    fn number<const N: usize>(&mut self, vm: &mut Vm) -> Py<[u8; N]> {
        self.get(vm, N)?.try_into().map_err(|_| eof())
    }
    fn byte(&mut self, vm: &mut Vm) -> Py<u8> {
        Ok(self.number::<1>(vm)?[0])
    }
    fn int(&mut self, vm: &mut Vm) -> Py<i32> {
        Ok(i32::from_le_bytes(self.number(vm)?))
    }
    fn len(&mut self, vm: &mut Vm) -> Py<usize> {
        usize::try_from(self.int(vm)?).map_err(|_| bad_size())
    }
    fn double(&mut self, vm: &mut Vm, binary: bool) -> Py<f64> {
        if binary {
            return Ok(f64::from_le_bytes(self.number(vm)?));
        }
        let n = self.byte(vm)? as usize;
        let data = self.get(vm, n)?;
        std::str::from_utf8(&data)
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .ok_or_else(|| value_error("bad marshal data (invalid float)"))
    }
    fn long(&mut self, vm: &mut Vm) -> Py {
        let count = self.int(vm)?;
        if count == 0 {
            return Ok(V::int(0));
        }
        let n = count.checked_abs().ok_or_else(bad_size)? as usize;
        let data = self.get(vm, n * 2)?;
        let mut bytes = Vec::with_capacity(data.len());
        let mut acc = 0u32;
        let mut bits = 0;
        for (i, b) in data.as_chunks::<2>().0.iter().enumerate() {
            let digit = u16::from_le_bytes([b[0], b[1]]);
            if digit >= 0x8000 || (digit == 0 && i + 1 == n) {
                return Err(value_error("bad marshal data (invalid long digit)"));
            }
            acc |= u32::from(digit) << bits;
            bits += 15;
            while bits >= 8 {
                bytes.push(acc as u8);
                acc >>= 8;
                bits -= 8;
            }
        }
        if bits != 0 {
            bytes.push(acc as u8)
        }
        let sign = if count < 0 { Sign::Minus } else { Sign::Plus };
        Ok(V::big(BigInt::from_bytes_le(sign, &bytes)))
    }
    fn scalar(&mut self, vm: &mut Vm, tag: u8, allow: bool) -> Py {
        Ok(match tag {
            b'N' => V::NONE,
            b'F' => V::FALSE,
            b'T' => V::TRUE,
            b'.' => V::ellipsis(),
            b'S' => vm.classes["StopIteration"].clone(),
            b'i' => {
                // A fresh integer record has its own identity outside the
                // small integer cache. A reference record reuses that value.
                let n = self.int(vm)?;
                if (-5..=256).contains(&n) {
                    V::int(i64::from(n))
                } else {
                    V::new(Obj::Big(n.into()))
                }
            }
            b'I' => V::int(i64::from_le_bytes(self.number(vm)?)),
            b'l' => self.long(vm)?,
            b'f' | b'g' => V::float(self.double(vm, tag == b'g')?),
            b'x' | b'y' => V::complex(self.double(vm, tag == b'y')?, self.double(vm, tag == b'y')?),
            b's' => {
                let n = self.len(vm)?;
                V::bytes(self.get(vm, n)?)
            }
            b'u' | b't' | b'A' | b'a' | b'Z' | b'z' => {
                let n = if matches!(tag, b'Z' | b'z') {
                    self.byte(vm)? as usize
                } else {
                    self.len(vm)?
                };
                let b = self.get(vm, n)?;
                let s = if matches!(tag, b'u' | b't') {
                    codec::decode(&b, "utf-8", "surrogatepass")?
                } else {
                    b.into_iter().map(char::from).collect()
                };
                let v = V::str(s);
                if matches!(tag, b't' | b'A' | b'Z') {
                    vm.standard("sys.intern", &[v], &Kw::new())?
                } else {
                    v
                }
            }
            b'c' => return Err(code_error(allow)),
            _ => return Err(value_error("bad marshal data (unknown type code)")),
        })
    }
}

// Decode into indices first. Mutable shells break valid cycles such as a tuple
// containing a list that points back to the tuple. No partially built immutable
// value can escape, even on a failed read or on a re-entrant file callback.
struct Node {
    tag: u8,
    children: Vec<usize>,
    value: Option<V>,
    finished: bool,
}
struct Frame {
    index: usize,
    remaining: Option<usize>,
}
pub(super) fn read(vm: &mut Vm, mut input: Input, allow: bool) -> Py {
    let mut nodes: Vec<Node> = Vec::new();
    let mut refs: Vec<usize> = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    loop {
        if let Some(f) = stack.last() {
            if f.remaining == Some(0) {
                nodes[f.index].finished = true;
                stack.pop();
                continue;
            }
            if stack.len() >= DEPTH {
                return Err(too_deep());
            }
        } else if !nodes.is_empty() {
            break;
        }
        let raw = input.byte(vm)?;
        let tag = raw & !REF;
        if tag == b'0' {
            let Some(f) = stack.pop() else {
                return Err(ty("NULL object in marshal data"));
            };
            if f.remaining.is_some() || !nodes[f.index].children.len().is_multiple_of(2) {
                return Err(value_error("bad marshal data (unexpected null)"));
            }
            nodes[f.index].finished = true;
            continue;
        }
        let idx = if tag == b'r' {
            let id = input.len(vm)?;
            let &idx = refs.get(id).ok_or_else(invalid)?;
            if !nodes[idx].finished && matches!(nodes[idx].tag, b'}' | b'>' | b':') {
                return Err(invalid());
            }
            idx
        } else {
            nodes.len()
        };
        if let Some(parent) = stack.last_mut() {
            nodes[parent.index].children.push(idx);
            if let Some(rem) = &mut parent.remaining {
                *rem -= 1
            }
        }
        if tag == b'r' {
            continue;
        }
        if raw & REF != 0 {
            refs.push(idx)
        }
        let (remaining, value) = match tag {
            b'[' => (Some(input.len(vm)?), Some(V::list(vec![]))),
            b'(' => (Some(input.len(vm)?), None),
            b')' => (Some(input.byte(vm)? as usize), None),
            b'{' => (None, Some(V::dict())),
            b'}' => (None, None),
            b'<' => (Some(input.len(vm)?), Some(V::set(false))),
            b'>' => (Some(input.len(vm)?), None),
            b':' => (Some(3), None),
            _ => {
                let v = input.scalar(vm, tag, allow)?;
                nodes.push(Node {
                    tag,
                    value: Some(v),
                    children: Vec::new(),
                    finished: true,
                });
                continue;
            }
        };
        nodes.push(Node {
            tag,
            value,
            children: Vec::new(),
            finished: false,
        });
        stack.push(Frame {
            index: idx,
            remaining,
        });
    }
    assemble(vm, &mut nodes)
}

fn fill(vm: &mut Vm, tag: u8, obj: &V, items: Vec<V>) -> Py<()> {
    match tag {
        b'[' => {
            if let Some(Obj::List(data)) = obj.obj() {
                *data.borrow_mut() = items
            }
        }
        b'{' | b'}' => {
            for pair in items.as_chunks::<2>().0 {
                vm.put_item(obj, &pair[0], &pair[1])?;
            }
        }
        _ => {
            for key in items {
                vm.put_item(obj, &key, &V::NONE)?;
            }
        }
    }
    Ok(())
}
fn children(nodes: &[Node], idx: usize) -> Py<Vec<V>> {
    nodes[idx]
        .children
        .iter()
        .map(|&i| nodes[i].value.clone().ok_or_else(invalid))
        .collect()
}
fn assemble(vm: &mut Vm, nodes: &mut [Node]) -> Py {
    let mut work = Vec::new();
    for root in 0..nodes.len() {
        if nodes[root].value.is_some() {
            continue;
        }
        work.push((root, false));
        while let Some((idx, finish)) = work.pop() {
            if nodes[idx].value.is_some() {
                continue;
            }
            if !finish {
                if !nodes[idx].finished {
                    return Err(invalid());
                }
                nodes[idx].finished = false;
                work.push((idx, true));
                for &i in nodes[idx].children.iter().rev() {
                    if nodes[i].value.is_none() {
                        work.push((i, false))
                    }
                }
                continue;
            }
            let values = children(nodes, idx)?;
            let tag = nodes[idx].tag;
            nodes[idx].value = Some(match tag {
                b'(' | b')' => V::tuple(values),
                b':' => V::new(Obj::Slice(
                    values[0].clone(),
                    values[1].clone(),
                    values[2].clone(),
                )),
                _ => {
                    let obj = if tag == b'}' {
                        V::new(Obj::Dict(Box::default(), true))
                    } else {
                        V::set(true)
                    };
                    fill(vm, tag, &obj, values)?;
                    obj
                }
            });
        }
    }
    for (idx, node) in nodes.iter().enumerate() {
        if matches!(node.tag, b'[' | b'{' | b'<') {
            fill(
                vm,
                node.tag,
                node.value.as_ref().ok_or_else(invalid)?,
                children(nodes, idx)?,
            )?
        }
    }
    nodes
        .first()
        .and_then(|v| v.value.clone())
        .ok_or_else(invalid)
}
