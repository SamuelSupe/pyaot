use super::*;
use liblzma_sys as l;
use std::ptr::{null, null_mut};

pub struct Xz {
    raw: Box<l::lzma_stream>,
    pub check: u32,
    enc: bool,
}

// liblzma-sys's manual bindings omit lzma_options_delta. This matches the
// public layout in the bundled xz/src/liblzma/api/lzma/delta.h on Linux.
#[repr(C)]
struct Delta {
    kind: u32,
    dist: u32,
    reserved: [u32; 4],
    pointers: [*mut libc::c_void; 2],
}

enum Config {
    Lzma(l::lzma_options_lzma),
    Bcj(l::lzma_options_bcj),
    Delta(Delta),
}

fn status(code: u32) -> Py<()> {
    match code {
        l::LZMA_OK => Ok(()),
        l::LZMA_MEM_ERROR => Err(memory()),
        l::LZMA_MEMLIMIT_ERROR => Err(invalid("Memory usage limit exceeded")),
        l::LZMA_FORMAT_ERROR => Err(invalid("Input format not supported by decoder")),
        l::LZMA_OPTIONS_ERROR => Err(invalid("Invalid or unsupported options")),
        l::LZMA_DATA_ERROR => Err(invalid("Corrupt input data")),
        l::LZMA_BUF_ERROR => Err(invalid("Insufficient buffer space")),
        l::LZMA_UNSUPPORTED_CHECK => Err(invalid("Unsupported integrity check")),
        _ => Err(invalid("Internal error")),
    }
}

fn option(v: &V, key: &str, default: u32) -> Py<u32> {
    Ok(v.attr(key)
        .as_ref()
        .map(uint)
        .transpose()?
        .unwrap_or(default))
}

fn preset(level: u32) -> Py<l::lzma_options_lzma> {
    // SAFETY: C options contain plain integers and nullable pointers.
    let mut opt = unsafe { std::mem::zeroed() };
    if unsafe { l::lzma_lzma_preset(&mut opt, level) } != 0 {
        return Err(invalid("Invalid compression preset"));
    }
    Ok(opt)
}

impl Config {
    fn read(v: &V) -> Py<(u64, Self)> {
        if !v.storage().is_dict() {
            return Err(ty("Filter specifier must be a dict"));
        }
        let id = uint64(
            &v.attr("id")
                .ok_or_else(|| value_error("Filter specifier must have an id"))?,
        )?;
        let config = match id {
            l::LZMA_FILTER_LZMA1 | l::LZMA_FILTER_LZMA2 => {
                let mut settings = preset(option(v, "preset", l::LZMA_PRESET_DEFAULT)?)?;
                settings.dict_size = option(v, "dict_size", settings.dict_size)?;
                settings.lc = option(v, "lc", settings.lc)?;
                settings.lp = option(v, "lp", settings.lp)?;
                settings.pb = option(v, "pb", settings.pb)?;
                settings.mode = option(v, "mode", settings.mode)?;
                settings.nice_len = option(v, "nice_len", settings.nice_len)?;
                settings.mf = option(v, "mf", settings.mf)?;
                settings.depth = option(v, "depth", settings.depth)?;
                Self::Lzma(settings)
            }
            l::LZMA_FILTER_DELTA => Self::Delta(Delta {
                kind: 0,
                dist: option(v, "dist", 1)?,
                reserved: [0; 4],
                pointers: [null_mut(); 2],
            }),
            l::LZMA_FILTER_X86..=l::LZMA_FILTER_SPARC => Self::Bcj(l::lzma_options_bcj {
                start_offset: option(v, "start_offset", 0)?,
            }),
            _ => return Err(value_error("Invalid filter ID")),
        };
        Ok((id, config))
    }

    fn filter(&mut self, id: u64) -> l::lzma_filter {
        let options = match self {
            Self::Lzma(c) => std::ptr::from_mut(c).cast(),
            Self::Bcj(c) => std::ptr::from_mut(c).cast(),
            Self::Delta(c) => std::ptr::from_mut(c).cast(),
        };
        l::lzma_filter { id, options }
    }
}

fn terminator() -> l::lzma_filter {
    l::lzma_filter {
        id: l::LZMA_VLI_UNKNOWN,
        options: null_mut(),
    }
}

impl Xz {
    pub fn new(enc: bool, args: &[V]) -> Py<Self> {
        let fmt = int(&args[0])?;
        let check = int(&args[1])?;
        let level = uint(&args[2])?;
        let limit = if args[4].is_none() {
            u64::MAX
        } else {
            uint64(&args[4])?
        };
        let filters = tuple(&args[3])?;
        if filters.len() > 4 {
            return Err(value_error("Too many filters"));
        }
        if fmt == 3 && filters.is_empty() {
            return Err(value_error("Must specify filters for FORMAT_RAW"));
        }
        let mut configs = filters.iter().map(Config::read).collect::<Py<Vec<_>>>()?;
        let mut chain: Vec<_> = configs.iter_mut().map(|(id, c)| c.filter(*id)).collect();
        chain.push(terminator());
        let alone;
        let alone_ptr = if enc && fmt == 2 {
            match filters.len() {
                0 => {
                    alone = preset(level)?;
                    std::ptr::from_ref(&alone)
                }
                1 if chain[0].id == l::LZMA_FILTER_LZMA1 => chain[0].options.cast_const().cast(),
                _ => return Err(value_error("Invalid filter chain for FORMAT_ALONE")),
            }
        } else {
            null()
        };
        if fmt == 1 && enc && !(0..=15).contains(&check) {
            return Err(invalid("Unsupported integrity check"));
        }
        let mut result = Self {
            // SAFETY: an all-zero C stream is LZMA_STREAM_INIT.
            raw: Box::new(unsafe { std::mem::zeroed() }),
            enc,
            check: if fmt >= 2 { 0 } else { 16 },
        };
        let raw = &mut *result.raw;
        // SAFETY: chain is terminated and its options remain alive until the
        // initializer returns. None uses an externally owned preset dictionary.
        let rc = unsafe {
            match (enc, fmt) {
                (true, 1) if configs.is_empty() => l::lzma_easy_encoder(raw, level, check as u32),
                (true, 1) => l::lzma_stream_encoder(raw, chain.as_ptr(), check as u32),
                (true, 2) => l::lzma_alone_encoder(raw, alone_ptr),
                (true, 3) => l::lzma_raw_encoder(raw, chain.as_ptr()),
                (false, 0) => l::lzma_auto_decoder(raw, limit, l::LZMA_TELL_ANY_CHECK),
                (false, 1) => l::lzma_stream_decoder(raw, limit, l::LZMA_TELL_ANY_CHECK),
                (false, 2) => l::lzma_alone_decoder(raw, limit),
                (false, 3) => l::lzma_raw_decoder(raw, chain.as_ptr()),
                _ => return Err(value_error("Invalid container format")),
            }
        };
        status(rc)?;
        Ok(result)
    }

    pub(super) fn step(&mut self, src: &[u8], dst: &mut [u8], mode: i32) -> Py<Step> {
        let r = &mut *self.raw;
        r.next_in = src.as_ptr();
        r.avail_in = src.len();
        r.next_out = dst.as_mut_ptr();
        r.avail_out = dst.len();
        // SAFETY: liblzma may use the supplied slices only during lzma_code.
        // An integrity-check notification is not an output boundary.
        let rc = loop {
            let code = unsafe {
                l::lzma_code(
                    r,
                    if mode == 2 {
                        l::LZMA_FINISH
                    } else {
                        l::LZMA_RUN
                    },
                )
            };
            if !matches!(
                code,
                l::LZMA_GET_CHECK | l::LZMA_NO_CHECK | l::LZMA_UNSUPPORTED_CHECK
            ) {
                break code;
            }
            self.check = unsafe { l::lzma_get_check(r) };
        };
        r.next_in = null();
        r.next_out = null_mut();
        if rc != l::LZMA_STREAM_END
            && !(rc == l::LZMA_BUF_ERROR && mode == 0 && (r.avail_in == 0 || r.avail_out == 0))
        {
            status(rc)?;
        }
        Ok(Step {
            consumed: src.len() - r.avail_in,
            produced: dst.len() - r.avail_out,
            end: rc == l::LZMA_STREAM_END,
            again: mode == 2 || (!self.enc && r.avail_out == 0),
        })
    }
}
impl Drop for Xz {
    fn drop(&mut self) {
        // SAFETY: lzma_end also accepts a zero-initialized or failed stream.
        unsafe { l::lzma_end(&mut *self.raw) }
    }
}

pub fn properties(name: &str, args: &[V]) -> Py {
    if name == "check" {
        let check = int(&args[0])?;
        return Ok(V::bool(
            (0..=15).contains(&check) && unsafe { l::lzma_check_is_supported(check as u32) } != 0,
        ));
    }
    if name == "encode_filter" {
        let (id, mut config) = Config::read(&args[0])?;
        let f = config.filter(id);
        let mut size = 0;
        // SAFETY: the configuration is live and buffer length is obtained
        // from liblzma for exactly the same filter and options.
        status(unsafe { l::lzma_properties_size(&mut size, &f) })?;
        let mut bytes = allocated(size as usize)?;
        status(unsafe { l::lzma_properties_encode(&f, bytes.as_mut_ptr()) })?;
        return Ok(V::bytes(bytes));
    }
    let id = uint64(&args[0])?;
    let props = bytes_data(&args[1])?;
    let mut filters = [
        l::lzma_filter {
            id,
            options: null_mut(),
        },
        terminator(),
    ];
    // SAFETY: liblzma owns the decoded options. Inspect only fields defined
    // for this filter and release the allocation with its matching allocator.
    status(unsafe {
        l::lzma_properties_decode(&mut filters[0], null(), props.as_ptr(), props.len())
    })?;
    let p = filters[0].options;
    let dict = V::dict();
    dict.put("id", args[0].clone());
    let set = |k: &str, value: u32| dict.put(k, V::int(value as i64));
    unsafe {
        match id {
            l::LZMA_FILTER_LZMA1 | l::LZMA_FILTER_LZMA2 if !p.is_null() => {
                let opt = &*p.cast::<l::lzma_options_lzma>();
                set("dict_size", opt.dict_size);
                if id == l::LZMA_FILTER_LZMA1 {
                    set("lc", opt.lc);
                    set("lp", opt.lp);
                    set("pb", opt.pb);
                }
            }
            l::LZMA_FILTER_DELTA if !p.is_null() => set("dist", (*p.cast::<Delta>()).dist),
            l::LZMA_FILTER_X86..=l::LZMA_FILTER_SPARC if !p.is_null() => set(
                "start_offset",
                (*p.cast::<l::lzma_options_bcj>()).start_offset,
            ),
            _ => {}
        }
        l::lzma_filters_free(filters.as_mut_ptr(), null())
    }
    Ok(dict)
}
