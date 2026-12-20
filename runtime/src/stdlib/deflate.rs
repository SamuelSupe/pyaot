//! Streaming DEFLATE, zlib and gzip. The sys interface is the Rust zlib-rs
//! implementation. Its copy operations duplicate the window without preserving
//! a replay log of all input ever written.
use super::*;
use crate::methods::binary::bytes_data;
use libz_rs_sys as z;
use std::ffi::CStr;
use zlib_rs::{adler32, crc32};

pub struct Stream {
    inner: Box<z::z_stream>,
    compress: bool,
    dict: Option<Vec<u8>>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: only constructed after successful init/copy, exactly one end.
        unsafe {
            if self.compress {
                z::deflateEnd(&mut *self.inner);
            } else {
                z::inflateEnd(&mut *self.inner);
            }
        }
    }
}

fn checked(number: &V) -> Py<i32> {
    i32::try_from(number.as_i64()?)
        .map_err(|_| overflow("Python int too large to convert to C int"))
}
fn checksum(number: &V) -> Py<u32> {
    number
        .integer()
        .map(|i| (i & BigInt::from(u32::MAX)).to_u32().unwrap())
        .ok_or_else(|| ty("integer required"))
}
fn memory() -> V {
    err("MemoryError", "Unable to allocate compression buffers")
}

impl Stream {
    fn init(args: &[V]) -> Py<Self> {
        let encode = args[0].as_i64()? != 0;
        let bits = checked(&args[1])?;
        let mut inner = Box::new(z::z_stream::default());
        let size = size_of::<z::z_stream>() as i32;
        let valid = if encode {
            matches!(bits,-15..=-9|8..=15|25..=31)
        } else {
            matches!(bits,-15..=-8|0|8..=16|24..=32|40..=47)
        };
        if !valid {
            return Err(value_error("Invalid initialization option"));
        }
        let rc = if encode {
            let (level, method, mem, strategy) = (
                checked(&args[2])?,
                checked(&args[3])?,
                checked(&args[4])?,
                checked(&args[5])?,
            );
            if !(-1..=9).contains(&level)
                || method != 8
                || !(1..=9).contains(&mem)
                || !(0..=4).contains(&strategy)
            {
                return Err(value_error("Invalid initialization option"));
            }
            // SAFETY: a fresh stream, default Rust allocator and matching ABI.
            unsafe {
                z::deflateInit2_(
                    &mut *inner,
                    level,
                    method,
                    bits,
                    mem,
                    strategy,
                    z::zlibVersion(),
                    size,
                )
            }
        } else {
            // SAFETY: same initialization contract with an inflate window.
            unsafe { z::inflateInit2_(&mut *inner, bits, z::zlibVersion(), size) }
        };
        if rc == z::Z_MEM_ERROR {
            return Err(memory());
        }
        if rc != z::Z_OK {
            return Err(value_error("Invalid initialization option"));
        }
        let mut state = Self {
            inner,
            compress: encode,
            dict: None,
        };
        if !args[6].is_none() {
            let d = bytes_data(&args[6])?;
            if d.len() > u32::MAX as usize {
                return Err(overflow("zdict is too long"));
            }
            if encode || bits < 0 {
                state.dictionary(&d)?;
            } else if !d.is_empty() {
                state.dict = Some(d);
            }
        }
        Ok(state)
    }
    fn dictionary(&mut self, d: &[u8]) -> Py<()> {
        // SAFETY: active stream and a checked, borrowed slice. The call copies
        // dictionary bytes into the stream's own window before returning.
        let status = unsafe {
            if self.compress {
                z::deflateSetDictionary(&mut *self.inner, d.as_ptr(), d.len() as u32)
            } else {
                z::inflateSetDictionary(&mut *self.inner, d.as_ptr(), d.len() as u32)
            }
        };
        if status != z::Z_OK {
            return Err(value_error("Invalid dictionary"));
        }
        Ok(())
    }
    fn copy(&mut self) -> Py<Self> {
        let mut inner = Box::new(z::z_stream::default());
        let mut empty = 0;
        self.inner.next_out = &mut empty;
        // SAFETY: the source is live, the target is distinct and fresh. The
        // temporary non-null pointer has zero capacity, required for inflateCopy.
        let rc = unsafe {
            if self.compress {
                z::deflateCopy(&mut *inner, &mut *self.inner)
            } else {
                z::inflateCopy(&mut *inner, &*self.inner)
            }
        };
        self.inner.next_out = std::ptr::null_mut();
        if rc == z::Z_MEM_ERROR {
            return Err(memory());
        }
        if rc != z::Z_OK {
            return Err(value_error("Inconsistent stream state"));
        }
        inner.next_out = std::ptr::null_mut();
        Ok(Self {
            inner,
            compress: self.compress,
            dict: self.dict.clone(),
        })
    }
    fn value(self) -> V {
        V::new(Obj::ZStream(Box::new(RefCell::new(self))))
    }
    fn step(&mut self, input: &[u8], out: &mut [u8], flush: i32) -> (i32, usize, usize) {
        let n = input.len().min(u32::MAX as usize);
        let stream = &mut *self.inner;
        stream.next_in = input.as_ptr();
        stream.avail_in = n as u32;
        stream.next_out = out.as_mut_ptr();
        stream.avail_out = out.len() as u32;
        // SAFETY: input and output are disjoint live slices, their lengths fit
        // the ABI, no callbacks can reenter. Clear pointers before releasing them.
        let rc = unsafe {
            if self.compress {
                z::deflate(stream, flush)
            } else {
                z::inflate(stream, flush)
            }
        };
        let used = n - stream.avail_in as usize;
        let written = out.len() - stream.avail_out as usize;
        stream.next_in = std::ptr::null();
        stream.next_out = std::ptr::null_mut();
        stream.avail_in = 0;
        stream.avail_out = 0;
        (rc, used, written)
    }
    fn run(&mut self, data: &[u8], max: usize, flush: i32) -> Py {
        let mut output = Vec::new();
        let mut pos = 0;
        let mut tmp = vec![0; 16384.min(max)];
        let mut eof = false;
        while output.len() < max {
            let room = tmp.len().min(max - output.len());
            let op = if data.len() - pos > u32::MAX as usize {
                z::Z_NO_FLUSH
            } else {
                flush
            };
            let (status, used, made) = self.step(&data[pos..], &mut tmp[..room], op);
            output.try_reserve(made).map_err(|_| memory())?;
            output.extend_from_slice(&tmp[..made]);
            pos += used;
            match status {
                z::Z_STREAM_END => {
                    eof = true;
                    break;
                }
                z::Z_NEED_DICT if self.dict.is_some() => {
                    let dict = self.dict.take().unwrap();
                    self.dictionary(&dict)?;
                    continue;
                }
                z::Z_OK | z::Z_BUF_ERROR => {}
                z::Z_MEM_ERROR => return Err(memory()),
                other => {
                    let what = if self.compress {
                        "compressing"
                    } else {
                        "decompressing"
                    };
                    let message = if self.inner.msg.is_null() {
                        String::new()
                    } else {
                        // SAFETY: zlib-rs uses static NUL-terminated diagnostics.
                        format!(
                            ": {}",
                            unsafe { CStr::from_ptr(self.inner.msg) }.to_string_lossy()
                        )
                    };
                    return Err(value_error(format!(
                        "Error {other} while {what} data{message}"
                    )));
                }
            }
            if (used == 0 && made == 0) || (pos == data.len() && made < room) {
                break;
            }
        }
        Ok(V::tuple(vec![
            V::bytes(output),
            V::bytes(data[pos..].to_vec()),
            V::bool(eof),
        ]))
    }
}
pub fn call(name: &str, args: &[V], kw: &Kw) -> Py {
    no_kw(name, kw)?;
    match name {
        "create" => {
            arity(name, args, 7, 7)?;
            Stream::init(args).map(Stream::value)
        }
        "copy" | "run" => {
            let count = if name == "copy" { 1 } else { 4 };
            arity(name, args, count, count)?;
            let Some(Obj::ZStream(stream)) = args[0].obj() else {
                return Err(ty("expected a compression stream"));
            };
            if name == "copy" {
                return stream.borrow_mut().copy().map(Stream::value);
            }
            let bytes = bytes_data(&args[1])?;
            let limit = args[2].as_i64()?;
            let flush = checked(&args[3])?;
            if !(0..=5).contains(&flush) {
                return Err(value_error("Invalid flush mode"));
            }
            let max = if limit < 0 {
                usize::MAX
            } else {
                limit as usize
            };
            stream.borrow_mut().run(&bytes, max, flush)
        }
        "adler32" | "crc32" => {
            arity(name, args, 2, 2)?;
            let data = bytes_data(&args[0])?;
            let initial = checksum(&args[1])?;
            let sum = if name == "adler32" {
                adler32::adler32(initial, &data)
            } else {
                crc32::crc32(initial, &data)
            };
            Ok(V::int(sum.into()))
        }
        "adler32_combine" | "crc32_combine" => {
            arity(name, args, 3, 3)?;
            let a = checksum(&args[0])?;
            let b = checksum(&args[1])?;
            let count =
                u64::try_from(args[2].as_i64()?).map_err(|_| value_error("Negative length"))?;
            let value = if name == "adler32_combine" {
                adler32::adler32_combine(a, b, count)
            } else {
                crc32::crc32_combine(a, b, count)
            };
            Ok(V::int(value.into()))
        }
        _ => Err(unsupported(name)),
    }
}
