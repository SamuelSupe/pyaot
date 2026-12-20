//! Linux locale services. The guest runs on a single OS thread. Values exposed
//! by libc are copied before another libc call or a Python callback can run.
use super::*;
use libc::{nl_item, wchar_t};
use std::ffi::{CStr, CString, c_char};

unsafe extern "C" {
    fn wcscoll(a: *const wchar_t, b: *const wchar_t) -> i32;
    fn wcsxfrm(dest: *mut wchar_t, src: *const wchar_t, n: usize) -> usize;
}

macro_rules! locale_items{
    ($($item:ident),* $(,)?)=>{
        const ITEMS:&[(&str,nl_item)]=&[$((stringify!($item),libc::$item),)*("_DATE_FMT",0x2006c)];
    }
}
locale_items!(
    CODESET,
    RADIXCHAR,
    THOUSEP,
    D_FMT,
    D_T_FMT,
    T_FMT,
    T_FMT_AMPM,
    AM_STR,
    PM_STR,
    CRNCYSTR,
    YESEXPR,
    NOEXPR,
    ABDAY_1,
    ABDAY_2,
    ABDAY_3,
    ABDAY_4,
    ABDAY_5,
    ABDAY_6,
    ABDAY_7,
    DAY_1,
    DAY_2,
    DAY_3,
    DAY_4,
    DAY_5,
    DAY_6,
    DAY_7,
    ABMON_1,
    ABMON_2,
    ABMON_3,
    ABMON_4,
    ABMON_5,
    ABMON_6,
    ABMON_7,
    ABMON_8,
    ABMON_9,
    ABMON_10,
    ABMON_11,
    ABMON_12,
    MON_1,
    MON_2,
    MON_3,
    MON_4,
    MON_5,
    MON_6,
    MON_7,
    MON_8,
    MON_9,
    MON_10,
    MON_11,
    MON_12,
    ERA,
    ERA_D_FMT,
    ERA_D_T_FMT,
    ERA_T_FMT,
    ALT_DIGITS
);

pub fn init(vm: &mut Vm, attrs: &V) -> Py {
    let data = V::dict();
    data.put("__module__", V::str("locale"));
    let error = vm.make_class("Error", vec![vm.classes["Exception"].clone()], data)?;
    attrs.put("Error", error);
    macro_rules! constants{($($key:ident),*)=>{$(attrs.put(stringify!($key),V::int(libc::$key as i64));)*}}
    constants!(
        LC_CTYPE,
        LC_TIME,
        LC_NUMERIC,
        LC_MONETARY,
        LC_COLLATE,
        LC_MESSAGES,
        LC_ALL
    );
    attrs.put("CHAR_MAX", V::int(c_char::MAX.into()));
    for &(name, id) in ITEMS {
        attrs.put(name, V::int(id.into()));
    }
    export(
        attrs,
        "_locale",
        "getencoding setlocale localeconv strcoll strxfrm nl_langinfo",
    );
    ok()
}

unsafe fn copied(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: callers provide a live, nul-terminated string from glibc.
    let raw = unsafe { CStr::from_ptr(p) }.to_bytes();
    codec::os_decode(raw)
}
// glibc uses unsigned char on AArch64 and signed char on x86-64.
const GROUP_END: u8 = c_char::MAX.to_ne_bytes()[0];
unsafe fn grouping(p: *const c_char) -> Vec<u8> {
    if p.is_null() {
        return vec![];
    }
    // SAFETY: lconv's grouping arrays end with zero or CHAR_MAX.
    let mut seq = Vec::new();
    let mut index = 0;
    loop {
        let size = unsafe { *p.cast::<u8>().add(index) };
        if size == 0 && seq.is_empty() {
            break;
        }
        seq.push(size);
        if size == 0 || size == GROUP_END {
            break;
        }
        index += 1;
    }
    seq
}
fn conventions() -> V {
    let d = V::dict();
    // SAFETY: localeconv returns a pointer to the active libc locale. Only
    // primitive values are constructed here and no guest code is invoked.
    unsafe {
        let c = &*libc::localeconv();
        macro_rules! strings{($($field:ident),*)=>{$(d.put(stringify!($field),V::str(copied(c.$field)));)*}}
        macro_rules! ints{($($field:ident),*)=>{$(d.put(stringify!($field),V::int(c.$field.into()));)*}}
        strings!(
            int_curr_symbol,
            currency_symbol,
            mon_decimal_point,
            mon_thousands_sep,
            positive_sign,
            negative_sign,
            decimal_point,
            thousands_sep
        );
        ints!(
            int_frac_digits,
            frac_digits,
            p_cs_precedes,
            p_sep_by_space,
            n_cs_precedes,
            n_sep_by_space,
            p_sign_posn,
            n_sign_posn
        );
        for (name, ptr) in [("grouping", c.grouping), ("mon_grouping", c.mon_grouping)] {
            d.put(
                name,
                V::list(
                    grouping(ptr)
                        .into_iter()
                        .map(|b| V::int(b.into()))
                        .collect(),
                ),
            );
        }
    }
    d
}

fn wide(s: &V) -> Py<Vec<wchar_t>> {
    let mut units = Vec::new();
    for c in pytext::points(s.as_str()?) {
        if c == 0 {
            return Err(value_error("embedded null character"));
        }
        units.push(c as wchar_t)
    }
    units.push(0);
    Ok(units)
}

fn transform(x: &V) -> Py {
    let src = wide(x)?;
    // SAFETY: src is nul-terminated and wcsxfrm writes at most n elements.
    // Allocate from the required count, plus one for the terminator.
    let mut buf = vec![0; src.len()];
    loop {
        let needed = unsafe { wcsxfrm(buf.as_mut_ptr(), src.as_ptr(), buf.len()) };
        if needed < buf.len() {
            buf.truncate(needed);
            if buf.iter().any(|&ch| !(0..=0x10ffff).contains(&ch)) {
                return Err(value_error("invalid collation key"));
            }
            return Ok(V::str(pytext::from_points(
                buf.into_iter().map(|v| u32::from_ne_bytes(v.to_ne_bytes())),
            )));
        }
        let n = needed
            .checked_add(1)
            .ok_or_else(|| overflow("collation key is too long"))?;
        buf.try_reserve_exact(n - buf.len())
            .map_err(|_| err("MemoryError", "cannot allocate collation key"))?;
        buf.resize(n, 0);
    }
}

pub fn call(vm: &mut Vm, n: &str, args: &[V], kw: &Kw) -> Py {
    no_kw(n, kw)?;
    match n {
        "setlocale" => {
            arity(n, args, 1, 2)?;
            let cat = vm.index(&args[0])?;
            let locale = args
                .get(1)
                .filter(|v| !v.is_none())
                .map(|v| -> Py<CString> {
                    CString::new(v.as_str()?).map_err(|_| value_error("embedded null character"))
                })
                .transpose()?;
            let category =
                i32::try_from(cat).map_err(|_| overflow("locale category is out of range"))?;
            let current = if (0..=libc::LC_ALL).contains(&category) {
                // SAFETY: the optional C string lives through this call. Copy
                // the returned static string before changing any locale.
                unsafe {
                    libc::setlocale(
                        category,
                        locale.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
                    )
                }
            } else {
                std::ptr::null_mut()
            };
            if current.is_null() {
                let cls = vm
                    .modules
                    .attr("_locale")
                    .and_then(|m| m.attrs()?.attr("Error"))
                    .unwrap_or_default();
                let msg = if locale.is_some() {
                    "unsupported locale setting"
                } else {
                    "locale query failed"
                };
                return Err(Fault::make("Error", cls, vec![V::str(msg)]));
            }
            Ok(V::str(unsafe { copied(current) }))
        }
        "localeconv" => {
            arity(n, args, 0, 0)?;
            Ok(conventions())
        }
        "getencoding" | "nl_langinfo" => {
            let item = if n == "getencoding" {
                arity(n, args, 0, 0)?;
                libc::CODESET
            } else {
                arity(n, args, 1, 1)?;
                let id = vm.index(&args[0])?;
                ITEMS
                    .iter()
                    .find(|(_, v)| i64::from(*v) == id)
                    .ok_or_else(|| value_error("unsupported langinfo constant"))?
                    .1
            };
            // SAFETY: only string-valued nl_items from the public table are queried.
            Ok(V::str(unsafe { copied(libc::nl_langinfo(item)) }))
        }
        "strcoll" => {
            arity(n, args, 2, 2)?;
            let (a, b) = (wide(&args[0])?, wide(&args[1])?);
            // SAFETY: both buffers are nul-terminated wide strings.
            Ok(V::int(unsafe { wcscoll(a.as_ptr(), b.as_ptr()) }.into()))
        }
        "strxfrm" => {
            arity(n, args, 1, 1)?;
            transform(&args[0])
        }
        _ => Err(unsupported(n)),
    }
}

// 'n' formats group digits right-to-left. A zero in the grouping sequence
// repeats its predecessor, CHAR_MAX stops grouping the remaining prefix.
pub fn number(body: &str, min_width: usize) -> String {
    if !body.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        return body.to_owned();
    }
    // SAFETY: the returned C strings are consumed before any guest call.
    let (decimal, sep, steps) = unsafe {
        let loc = &*libc::localeconv();
        (
            copied(loc.decimal_point),
            copied(loc.thousands_sep),
            grouping(loc.grouping),
        )
    };
    let split = body.find(['.', 'e', 'E']).unwrap_or(body.len());
    let (digits, rest) = body.split_at(split);
    let suffix = if let Some(tail) = rest.strip_prefix('.') {
        format!("{decimal}{tail}")
    } else {
        rest.to_owned()
    };
    let width = min_width.saturating_sub(pytext::len(&suffix));
    let mut reversed = digits.bytes().rev();
    let mut output = Vec::new();
    let mut used = 0;
    let mut index = 0;
    let mut previous = 0;
    let sep_width = pytext::len(&sep);
    while reversed.len() > 0 || used < width {
        let next = steps.get(index).copied().unwrap_or(GROUP_END);
        let size = if next == GROUP_END {
            usize::MAX
        } else if next == 0 {
            previous
        } else {
            index += 1;
            next as usize
        };
        if size == 0 {
            break;
        }
        previous = size;
        if used > 0 {
            used += sep_width
        }
        let count = size.min(reversed.len().max(width.saturating_sub(used)).max(1));
        let mut group = reversed
            .by_ref()
            .take(count)
            .map(char::from)
            .collect::<String>();
        group.extend(std::iter::repeat_n('0', count - group.len()));
        output.push(group.chars().rev().collect::<String>());
        used += count;
    }
    output.reverse();
    output.join(&sep) + &suffix
}
