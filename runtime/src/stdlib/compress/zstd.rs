use super::*;
use std::ffi::CStr;
use z::ZSTD_cParameter as CParam;
use z::ZSTD_dParameter as DParam;
use zstd_sys as z;

enum Context {
    Encode(*mut z::ZSTD_CCtx),
    Decode(*mut z::ZSTD_DCtx),
}

enum Prepared {
    Compression(*mut z::ZSTD_CDict),
    Decompression(*mut z::ZSTD_DDict),
}

impl Drop for Prepared {
    fn drop(&mut self) {
        // SAFETY: a prepared dictionary outlives its context. Each pointer
        // is the non-null result of its corresponding create function.
        unsafe {
            match *self {
                Self::Compression(p) => z::ZSTD_freeCDict(p),
                Self::Decompression(p) => z::ZSTD_freeDDict(p),
            }
        };
    }
}

pub struct Zstd {
    // Fields drop in declaration order. The context borrows the dictionary.
    context: Context,
    prepared: Option<Prepared>,
    // A prefix is borrowed (not copied) until the frame is complete.
    prefix: Vec<u8>,
}

fn checked(code: usize) -> Py<usize> {
    // SAFETY: error names are NUL-terminated static strings owned by zstd.
    if unsafe { z::ZSTD_isError(code) } != 0 {
        let reason = unsafe { CStr::from_ptr(z::ZSTD_getErrorName(code)) };
        Err(invalid(&reason.to_string_lossy()))
    } else {
        Ok(code)
    }
}

fn cparam(key: i32) -> Py<CParam> {
    // Never cast an arbitrary integer to a Rust enum, including when a
    // caller bypasses the public wrappers and calls _pack directly.
    match key {
        100 => Ok(CParam::ZSTD_c_compressionLevel),
        101 => Ok(CParam::ZSTD_c_windowLog),
        102 => Ok(CParam::ZSTD_c_hashLog),
        103 => Ok(CParam::ZSTD_c_chainLog),
        104 => Ok(CParam::ZSTD_c_searchLog),
        105 => Ok(CParam::ZSTD_c_minMatch),
        106 => Ok(CParam::ZSTD_c_targetLength),
        107 => Ok(CParam::ZSTD_c_strategy),
        130 => Ok(CParam::ZSTD_c_targetCBlockSize),
        160 => Ok(CParam::ZSTD_c_enableLongDistanceMatching),
        161 => Ok(CParam::ZSTD_c_ldmHashLog),
        162 => Ok(CParam::ZSTD_c_ldmMinMatch),
        163 => Ok(CParam::ZSTD_c_ldmBucketSizeLog),
        164 => Ok(CParam::ZSTD_c_ldmHashRateLog),
        200 => Ok(CParam::ZSTD_c_contentSizeFlag),
        201 => Ok(CParam::ZSTD_c_checksumFlag),
        202 => Ok(CParam::ZSTD_c_dictIDFlag),
        400 => Ok(CParam::ZSTD_c_nbWorkers),
        401 => Ok(CParam::ZSTD_c_jobSize),
        402 => Ok(CParam::ZSTD_c_overlapLog),
        _ => Err(invalid("Invalid compression parameter")),
    }
}
fn dparam(key: i32) -> Py<DParam> {
    if key == 100 {
        Ok(DParam::ZSTD_d_windowLogMax)
    } else {
        Err(invalid("Invalid decompression parameter"))
    }
}

impl Zstd {
    pub fn new(enc: bool, args: &[V]) -> Py<Self> {
        let dictionary = bytes_data(&args[2])?;
        let raw = args[3].as_i64()? != 0;
        let mode = int(&args[4])?;
        let prefix = mode == 2;
        let mut level = if args[0].is_none() { 0 } else { int(&args[0])? };
        // SAFETY: create/free are paired by Context::drop even on errors.
        let context = unsafe {
            if enc {
                let c = z::ZSTD_createCCtx();
                if c.is_null() {
                    return Err(memory());
                }
                Context::Encode(c)
            } else {
                let d = z::ZSTD_createDCtx();
                if d.is_null() {
                    return Err(memory());
                }
                Context::Decode(d)
            }
        };
        let mut result = Self {
            context,
            prepared: None,
            prefix: Vec::new(),
        };
        if !args[0].is_none() {
            result.set(100, int(&args[0])?)?;
        }
        for pair in tuple(&args[1])? {
            let [key, value] = tuple(pair)? else {
                return Err(ty("expected (parameter, value) pair"));
            };
            let (key, value) = (int(key)?, int(value)?);
            if key == 100 {
                level = value;
            }
            result.set(key, value)?;
        }
        if !dictionary.is_empty() {
            let ptr = dictionary.as_ptr().cast();
            let len = dictionary.len();
            let copy = z::ZSTD_dictLoadMethod_e::ZSTD_dlm_byCopy;
            let kind = if raw {
                z::ZSTD_dictContentType_e::ZSTD_dct_rawContent
            } else {
                z::ZSTD_dictContentType_e::ZSTD_dct_fullDict
            };
            if mode == 0 {
                // SAFETY: createCDict/createDDict consume this slice during
                // construction and own their own copy for all future frames.
                unsafe {
                    match result.context {
                        Context::Encode(c) => {
                            let d = z::ZSTD_createCDict(ptr, len, level);
                            if d.is_null() {
                                return Err(invalid(
                                    "Cannot create ZSTD_CDict: corrupted dictionary content.",
                                ));
                            }
                            result.prepared = Some(Prepared::Compression(d));
                            checked(z::ZSTD_CCtx_refCDict(c, d))?;
                        }
                        Context::Decode(c) => {
                            let d = z::ZSTD_createDDict(ptr, len);
                            if d.is_null() {
                                return Err(invalid(
                                    "Cannot create ZSTD_DDict: corrupted dictionary content.",
                                ));
                            }
                            result.prepared = Some(Prepared::Decompression(d));
                            checked(z::ZSTD_DCtx_refDDict(c, d))?;
                        }
                    }
                }
                return Ok(result);
            }
            // SAFETY: dictionaries are copied into the context. The Vec stays
            // alive in the stream when refPrefix borrows its heap allocation.
            if prefix {
                result.prefix = dictionary;
            }
            checked(unsafe {
                match result.context {
                    Context::Encode(c) if prefix => z::ZSTD_CCtx_refPrefix(c, ptr, len),
                    Context::Decode(d) if prefix => z::ZSTD_DCtx_refPrefix(d, ptr, len),
                    Context::Encode(c) => {
                        z::ZSTD_CCtx_loadDictionary_advanced(c, ptr, len, copy, kind)
                    }
                    Context::Decode(d) => {
                        z::ZSTD_DCtx_loadDictionary_advanced(d, ptr, len, copy, kind)
                    }
                }
            })?;
        }
        Ok(result)
    }

    fn set(&mut self, key: i32, value: i32) -> Py<()> {
        // SAFETY: context variant determines the allowed parameter namespace.
        checked(unsafe {
            match self.context {
                Context::Encode(c) => z::ZSTD_CCtx_setParameter(c, cparam(key)?, value),
                Context::Decode(d) => z::ZSTD_DCtx_setParameter(d, dparam(key)?, value),
            }
        })?;
        Ok(())
    }

    pub(super) fn step(&mut self, src: &[u8], dst: &mut [u8], mode: i32) -> Py<Step> {
        use z::ZSTD_EndDirective::*;
        let mut input = z::ZSTD_inBuffer {
            src: src.as_ptr().cast(),
            size: src.len(),
            pos: 0,
        };
        let mut output = z::ZSTD_outBuffer {
            dst: dst.as_mut_ptr().cast(),
            size: dst.len(),
            pos: 0,
        };
        let action = match mode {
            0 => ZSTD_e_continue,
            1 => ZSTD_e_flush,
            _ => ZSTD_e_end,
        };
        // SAFETY: stream APIs honor the given slice lengths and do not keep
        // these buffer descriptors. No stable input/output option is enabled.
        let code = unsafe {
            match self.context {
                Context::Encode(c) => z::ZSTD_compressStream2(c, &mut output, &mut input, action),
                Context::Decode(d) => z::ZSTD_decompressStream(d, &mut output, &mut input),
            }
        };
        if let Err(error) = checked(code) {
            let reset = z::ZSTD_ResetDirective::ZSTD_reset_session_only;
            unsafe {
                match self.context {
                    Context::Encode(c) => z::ZSTD_CCtx_reset(c, reset),
                    Context::Decode(d) => z::ZSTD_DCtx_reset(d, reset),
                }
            };
            return Err(error);
        }
        let encoding = matches!(self.context, Context::Encode(_));
        Ok(Step {
            consumed: input.pos,
            produced: output.pos,
            end: code == 0 && (!encoding || mode == 2),
            again: if encoding {
                mode != 0 && code != 0
            } else {
                code != 0 && output.pos == dst.len()
            },
        })
    }
}
impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: the pointer is uniquely held and was created by libzstd.
        unsafe {
            match *self {
                Self::Encode(c) => z::ZSTD_freeCCtx(c),
                Self::Decode(d) => z::ZSTD_freeDCtx(d),
            }
        };
    }
}

fn dictionary(args: &[V]) -> Py {
    let samples = bytes_data(&args[0])?;
    let sizes = tuple(&args[1])?
        .iter()
        .map(|n| uint64(n).map(|n| n as usize))
        .collect::<Py<Vec<_>>>()?;
    let count = u32::try_from(sizes.len()).map_err(|_| overflow("too many samples"))?;
    let width = uint(&args[2])? as usize;
    if sizes
        .iter()
        .try_fold(0usize, |sum, &size| sum.checked_add(size))
        != Some(samples.len())
    {
        return Err(value_error(
            "The samples size tuple doesn't match the concatenation's size",
        ));
    }
    let previous = bytes_data(&args[3])?;
    let finalizing = args[5].as_i64()? != 0;
    let options = z::ZDICT_params_t {
        compressionLevel: int(&args[4])?,
        notificationLevel: 0,
        dictID: 0,
    };
    let mut output = allocated(width)?;
    let dest = output.as_mut_ptr().cast();
    let src = samples.as_ptr().cast();
    // SAFETY: lengths were checked against both buffers, including addition
    // overflow. The training and finalization routines are synchronous.
    let size = unsafe {
        if finalizing {
            z::ZDICT_finalizeDictionary(
                dest,
                width,
                previous.as_ptr().cast(),
                previous.len(),
                src,
                sizes.as_ptr(),
                count,
                options,
            )
        } else {
            z::ZDICT_trainFromBuffer(dest, width, src, sizes.as_ptr(), count)
        }
    };
    if unsafe { z::ZDICT_isError(size) } != 0 {
        let reason = unsafe { CStr::from_ptr(z::ZDICT_getErrorName(size)) };
        return Err(invalid(&reason.to_string_lossy()));
    }
    output.truncate(size);
    Ok(V::bytes(output))
}

pub fn helper(name: &str, args: &[V]) -> Py {
    match name {
        "version" => {
            // SAFETY: these query global immutable library metadata.
            unsafe {
                Ok(V::tuple(vec![
                    V::str(
                        CStr::from_ptr(z::ZSTD_versionString())
                            .to_string_lossy()
                            .as_ref(),
                    ),
                    V::int(z::ZSTD_versionNumber() as i64),
                    V::int(z::ZSTD_defaultCLevel() as i64),
                    V::int(z::ZSTD_DStreamOutSize() as i64),
                ]))
            }
        }
        "bounds" => {
            let key = int(&args[0])?;
            let b = unsafe {
                if args[1].as_i64()? != 0 {
                    z::ZSTD_cParam_getBounds(cparam(key)?)
                } else {
                    z::ZSTD_dParam_getBounds(dparam(key)?)
                }
            };
            checked(b.error)?;
            Ok(V::tuple(vec![
                V::int(b.lowerBound as i64),
                V::int(b.upperBound as i64),
            ]))
        }
        "pledge" => {
            let size = if args[1].is_none() {
                u64::MAX
            } else {
                uint64(&args[1])?
            };
            let mut engine = stream(&args[0])?.borrow_mut();
            let Codec::Zstd(Zstd {
                context: Context::Encode(c),
                ..
            }) = &mut engine.codec
            else {
                return Err(ty("not a Zstandard compressor"));
            };
            checked(unsafe { z::ZSTD_CCtx_setPledgedSrcSize(*c, size) })?;
            ok()
        }
        "dictionary" => dictionary(args),
        "frame_size" | "dict_id" | "frame" => {
            let buffer = bytes_data(&args[0])?;
            let ptr = buffer.as_ptr().cast();
            let n = buffer.len();
            // SAFETY: these one-shot queries inspect at most n bytes.
            unsafe {
                if name == "dict_id" {
                    return Ok(V::int(z::ZSTD_getDictID_fromDict(ptr, n) as i64));
                }
                if name == "frame_size" {
                    return Ok(V::int(
                        checked(z::ZSTD_findFrameCompressedSize(ptr, n))? as i64
                    ));
                }
                let size = match z::ZSTD_getFrameContentSize(ptr, n) {
                    u64::MAX => V::NONE,
                    n if n == u64::MAX - 1 => {
                        return Err(invalid(
                            "Unable to get frame info: invalid or incomplete frame header",
                        ));
                    }
                    n => V::big(n.into()),
                };
                Ok(V::tuple(vec![
                    size,
                    V::int(z::ZSTD_getDictID_fromFrame(ptr, n) as i64),
                ]))
            }
        }
        _ => Err(ty("unknown Zstandard request")),
    }
}
