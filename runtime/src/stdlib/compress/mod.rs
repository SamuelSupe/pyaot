//! Stateful codecs. Inputs are copied before borrowing a stream and no
//! Python callback runs while a codec owns pointers into a Rust buffer.
use super::*;
use crate::methods::binary::bytes_data;
mod bzip;
mod xz;
mod zstd;

enum Codec {
    Bzip(bzip::Bzip),
    Xz(xz::Xz),
    Zstd(zstd::Zstd),
}

pub struct Engine {
    codec: Codec,
    encode: bool,
    closed: bool,
    input: Vec<u8>,
    cursor: usize,
}

// Re-enter a codec only for an unfinished flush, a partial input chunk,
// internal output to drain or a metadata boundary encountered by liblzma.
struct Step {
    consumed: usize,
    produced: usize,
    end: bool,
    again: bool,
}

fn memory() -> V {
    err("MemoryError", "Unable to allocate compression buffers")
}
fn invalid(message: &str) -> V {
    err("OSError", message)
}
fn uint(value: &V) -> Py<u32> {
    u32::try_from(value.as_i64()?).map_err(|_| overflow("value out of range for unsigned int"))
}
fn uint64(value: &V) -> Py<u64> {
    value
        .storage()
        .integer()
        .ok_or_else(|| ty("an integer is required"))?
        .to_u64()
        .ok_or_else(|| overflow("value out of range for unsigned long long"))
}
fn int(value: &V) -> Py<i32> {
    i32::try_from(value.as_i64()?).map_err(|_| overflow("value out of range for int"))
}
fn tuple(v: &V) -> Py<&[V]> {
    match v.obj() {
        Some(Obj::Tuple(items)) => Ok(items),
        _ => Err(ty("expected a tuple")),
    }
}
fn stream(v: &V) -> Py<&RefCell<Engine>> {
    match v.obj() {
        Some(Obj::Packed(s)) => Ok(s),
        _ => Err(ty("expected a compression stream")),
    }
}
fn allocated(size: usize) -> Py<Vec<u8>> {
    let mut buf = Vec::new();
    buf.py_reserve_exact(size).map_err(|_| memory())?;
    buf.resize(size, 0);
    Ok(buf)
}
fn wrap(codec: Codec, encode: bool) -> Py {
    let engine = Engine {
        codec,
        encode,
        closed: false,
        input: Vec::new(),
        cursor: 0,
    };
    Ok(V::new(Obj::Packed(Box::new(RefCell::new(engine)))))
}

impl Engine {
    fn process(&mut self, mut data: Vec<u8>, limit: i64, mode: i32) -> Py {
        if self.closed {
            return Err(if self.encode {
                value_error("Compressor has been flushed")
            } else {
                err("EOFError", "Already at end of stream")
            });
        }
        if !(0..=2).contains(&mode)
            || (!self.encode && mode != 0)
            || (mode == 1 && !matches!(self.codec, Codec::Zstd(_)))
        {
            return Err(value_error("Invalid compression mode"));
        }
        let limit = if self.encode || limit < 0 {
            usize::MAX
        } else {
            limit as usize
        };
        if self.input.len() == self.cursor {
            self.input = data;
            self.cursor = 0;
        } else if !data.is_empty() {
            if self.cursor > self.input.len() / 2 {
                self.input.drain(..self.cursor);
                self.cursor = 0;
            }
            self.input.try_reserve(data.len()).map_err(|_| memory())?;
            self.input.append(&mut data);
        }
        let mut out = Vec::new();
        let eof = loop {
            let offset = out.len();
            let capacity = (limit - offset).min(128 * 1024);
            out.py_reserve(capacity).map_err(|_| memory())?;
            out.resize(offset + capacity, 0);
            let src = &self.input[self.cursor..];
            let dst = &mut out[offset..];
            let step = match &mut self.codec {
                Codec::Bzip(b) => b.step(src, dst, mode),
                Codec::Xz(x) => x.step(src, dst, mode),
                Codec::Zstd(z) => z.step(src, dst, mode),
            };
            let step = match step {
                Ok(s) => s,
                Err(e) => {
                    self.input.clear();
                    self.cursor = 0;
                    return Err(e);
                }
            };
            self.cursor += step.consumed;
            out.truncate(offset + step.produced);
            if step.end || out.len() == limit {
                break step.end;
            }
            if !step.again && self.cursor == self.input.len() {
                break false;
            }
            if !step.again && step.produced == 0 && step.consumed == 0 {
                break false;
            }
        };
        self.closed = eof && (!self.encode || !matches!(self.codec, Codec::Zstd(_)));
        let needs_input = !eof && out.len() < limit && self.cursor == self.input.len();
        let unused = if !self.encode && eof {
            self.input[self.cursor..].to_vec()
        } else {
            Vec::new()
        };
        if eof || self.cursor == self.input.len() {
            self.input = Vec::new();
            self.cursor = 0;
        }
        let check = if let Codec::Xz(x) = &self.codec {
            x.check
        } else {
            0
        };
        Ok(V::tuple(vec![
            V::bytes(out),
            V::bool(eof),
            V::bool(needs_input),
            V::bytes(unused),
            V::int(check as i64),
        ]))
    }
}

pub fn call(name: &str, args: &[V], kw: &Kw) -> Py {
    no_kw(name, kw)?;
    let count = match name {
        "check" | "encode_filter" | "dict_id" | "frame" | "frame_size" => 1,
        "bzip" | "decode_filter" | "bounds" | "pledge" => 2,
        "run" => 4,
        "xz" | "zstd" | "dictionary" => 6,
        "version" => 0,
        _ => return Err(ty("unknown codec operation")),
    };
    arity(name, args, count, count)?;
    match name {
        "bzip" => {
            let enc = args[0].as_i64()? != 0;
            wrap(Codec::Bzip(bzip::Bzip::new(enc, int(&args[1])?)?), enc)
        }
        "xz" => {
            let enc = args[0].as_i64()? != 0;
            wrap(Codec::Xz(xz::Xz::new(enc, &args[1..])?), enc)
        }
        "zstd" => {
            let enc = args[0].as_i64()? != 0;
            wrap(Codec::Zstd(zstd::Zstd::new(enc, &args[1..])?), enc)
        }
        "run" => {
            let data = bytes_data(&args[1])?;
            let limit = args[2].as_i64()?;
            let mode = int(&args[3])?;
            stream(&args[0])?.borrow_mut().process(data, limit, mode)
        }
        "check" | "encode_filter" | "decode_filter" => xz::properties(name, args),
        _ => zstd::helper(name, args),
    }
}
