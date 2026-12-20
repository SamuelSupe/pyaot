use super::*;
use libbz2_rs_sys as bz;

pub struct Bzip {
    raw: Box<bz::bz_stream>,
    enc: bool,
}

impl Bzip {
    pub fn new(enc: bool, level: i32) -> Py<Self> {
        if enc && !(1..=9).contains(&level) {
            return Err(value_error("compresslevel must be between 1 and 9"));
        }
        // SAFETY: pointers and optional allocation hooks are nullable. libbz2
        // stores a back-pointer to the stream, so it must stay at a stable address.
        let mut raw: Box<bz::bz_stream> = Box::new(unsafe { std::mem::zeroed() });
        let rc = unsafe {
            if enc {
                bz::BZ2_bzCompressInit(&mut *raw, level, 0, 0)
            } else {
                bz::BZ2_bzDecompressInit(&mut *raw, 0, 0)
            }
        };
        if rc != bz::BZ_OK {
            return Err(if rc == bz::BZ_MEM_ERROR {
                memory()
            } else {
                invalid("Invalid initialization options")
            });
        }
        Ok(Self { raw, enc })
    }

    pub(super) fn step(&mut self, input: &[u8], out: &mut [u8], mode: i32) -> Py<Step> {
        if self.enc && mode == 0 && input.is_empty() {
            return Ok(Step {
                consumed: 0,
                produced: 0,
                end: false,
                again: false,
            });
        }
        let n = input.len().min(u32::MAX as usize);
        let r = &mut *self.raw;
        r.next_in = input.as_ptr().cast();
        r.avail_in = n as u32;
        r.next_out = out.as_mut_ptr().cast();
        r.avail_out = out.len() as u32;
        // SAFETY: the two disjoint slices remain valid for the entire call.
        let rc = unsafe {
            if self.enc {
                bz::BZ2_bzCompress(
                    r,
                    if mode == 2 && n == input.len() {
                        bz::BZ_FINISH
                    } else {
                        bz::BZ_RUN
                    },
                )
            } else {
                bz::BZ2_bzDecompress(r)
            }
        };
        r.next_in = std::ptr::null();
        r.next_out = std::ptr::null_mut();
        match rc {
            bz::BZ_OK | bz::BZ_RUN_OK | bz::BZ_FINISH_OK | bz::BZ_STREAM_END => {}
            bz::BZ_MEM_ERROR => return Err(memory()),
            bz::BZ_SEQUENCE_ERROR => {
                return Err(err("RuntimeError", "Invalid sequence of commands"));
            }
            _ => return Err(invalid("Invalid data stream")),
        }
        Ok(Step {
            consumed: n - r.avail_in as usize,
            produced: out.len() - r.avail_out as usize,
            end: rc == bz::BZ_STREAM_END,
            again: rc == bz::BZ_FINISH_OK || (!self.enc && r.avail_out == 0),
        })
    }
}

impl Drop for Bzip {
    fn drop(&mut self) {
        // SAFETY: successful initializations are paired with exactly one end.
        unsafe {
            if self.enc {
                bz::BZ2_bzCompressEnd(&mut *self.raw);
            } else {
                bz::BZ2_bzDecompressEnd(&mut *self.raw);
            }
        }
    }
}
