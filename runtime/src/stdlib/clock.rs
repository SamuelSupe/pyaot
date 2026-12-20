//! The scheduler and time.monotonic share Linux CLOCK_MONOTONIC. Local calendar
//! conversion uses the process time zone and the reentrant libc entry points.
use super::*;
use std::ffi::{CStr, CString};
use std::mem::MaybeUninit;
use std::time::Duration;

pub fn init(attrs: &V) {
    export(
        attrs,
        "_clock",
        "time time_ns monotonic monotonic_ns perf_counter perf_counter_ns \
        process_time process_time_ns thread_time thread_time_ns sleep clock_gettime clock_gettime_ns \
        clock_getres get_clock_info pthread_getcpuclockid ctime _thread_id _lock_timeout _wait_locked _broken_down localtime gmtime _format _timezone mktime",
    );
}
unsafe extern "C" {
    fn tzset();
}

fn read_clock(id: i32, resolution: bool) -> Py<libc::timespec> {
    let mut out = MaybeUninit::uninit();
    // Both entry points fill timespec on success.
    let status = unsafe {
        if resolution {
            libc::clock_getres(id, out.as_mut_ptr())
        } else {
            libc::clock_gettime(id, out.as_mut_ptr())
        }
    };
    if status != 0 {
        return Err(os_error(std::io::Error::last_os_error()));
    }
    Ok(unsafe { out.assume_init() })
}
fn seconds(t: libc::timespec) -> f64 {
    t.tv_sec as f64 + t.tv_nsec as f64 * 1e-9
}
fn breakdown(timestamp: i64, utc: bool) -> Py<libc::tm> {
    let mut out = MaybeUninit::uninit();
    // tm_zone points into libc's zone database. Copy its contents before
    // returning to Python, and never retain the pointer across user calls.
    let ptr = unsafe {
        if utc {
            libc::gmtime_r(&timestamp, out.as_mut_ptr())
        } else {
            libc::localtime_r(&timestamp, out.as_mut_ptr())
        }
    };
    if ptr.is_null() {
        return Err(os_error(std::io::Error::last_os_error()));
    }
    Ok(unsafe { out.assume_init() })
}
fn zone(t: &libc::tm) -> V {
    if t.tm_zone.is_null() {
        return V::NONE;
    }
    V::str(unsafe { CStr::from_ptr(t.tm_zone) }.to_string_lossy())
}
fn timezone() -> Py {
    unsafe { tzset() }
    let now = read_clock(libc::CLOCK_REALTIME, false)?.tv_sec;
    let year = now.div_euclid(31_556_952) * 31_556_952;
    let jan = breakdown(year + 14 * 86400, false)?;
    let jul = breakdown(year + 196 * 86400, false)?;
    let (standard, summer) = if jan.tm_isdst > jul.tm_isdst {
        (jul, jan)
    } else {
        (jan, jul)
    };
    Ok(V::tuple(vec![
        V::int(-standard.tm_gmtoff),
        V::int(-summer.tm_gmtoff),
        V::int(i64::from(standard.tm_isdst != summer.tm_isdst)),
        V::tuple(vec![zone(&standard), zone(&summer)]),
    ]))
}
fn clock(name: &str) -> Py<(i32, &'static str)> {
    Ok(match name {
        "time" => (libc::CLOCK_REALTIME, "CLOCK_REALTIME"),
        "monotonic" | "perf_counter" => (libc::CLOCK_MONOTONIC, "CLOCK_MONOTONIC"),
        "process_time" => (libc::CLOCK_PROCESS_CPUTIME_ID, "CLOCK_PROCESS_CPUTIME_ID"),
        "thread_time" => (libc::CLOCK_THREAD_CPUTIME_ID, "CLOCK_THREAD_CPUTIME_ID"),
        _ => return Err(value_error("unknown clock")),
    })
}
impl Vm {
    fn civil_tuple(&mut self, input: &V, valid: bool) -> Py<(libc::tm, Option<CString>)> {
        let Some(Obj::Tuple(items)) = input.storage().obj() else {
            return Err(ty("argument must be a 9-item sequence"));
        };
        if items.len() != 9 {
            return Err(ty("argument must be a 9-item sequence"));
        }
        let mut parts = [0; 9];
        for (out, x) in parts.iter_mut().zip(items) {
            *out = i32::try_from(self.index(x)?).map_err(|_| overflow("time value out of range"))?
        }
        let [
            year,
            mut mon,
            mut day,
            hour,
            min,
            sec,
            weekday,
            mut yday,
            dst,
        ] = parts;
        if valid {
            if mon == 0 {
                mon = 1
            }
            if day == 0 {
                day = 1
            }
            if yday == 0 {
                yday = 1
            }
            for (value, lo, hi, name) in [
                (mon, 1, 12, "month"),
                (day, 1, 31, "day of month"),
                (hour, 0, 23, "hour"),
                (min, 0, 59, "minute"),
                (sec, 0, 61, "seconds"),
                (yday, 1, 366, "day of year"),
            ] {
                if !(lo..=hi).contains(&value) {
                    return Err(value_error(format!("{name} out of range")));
                }
            }
            if weekday < -1 {
                return Err(value_error("day of week out of range"));
            }
        }
        let offset = self
            .get_optional(input, "tm_gmtoff")?
            .filter(|x| !x.is_none())
            .map(|v| v.as_i64())
            .transpose()?
            .unwrap_or(0);
        let zone = self
            .get_optional(input, "tm_zone")?
            .filter(|x| !x.is_none())
            .map(|s| CString::new(s.as_str()?).map_err(|_| value_error("embedded null character")))
            .transpose()?;
        // All fields of the Linux tm layout are integers or pointers.
        let mut t: libc::tm = unsafe { std::mem::zeroed() };
        t.tm_year = year
            .checked_sub(1900)
            .ok_or_else(|| overflow("year out of range"))?;
        t.tm_mon = mon
            .checked_sub(1)
            .ok_or_else(|| overflow("month out of range"))?;
        t.tm_mday = day;
        t.tm_hour = hour;
        t.tm_min = min;
        t.tm_sec = sec;
        t.tm_wday = (weekday.rem_euclid(7) + 1) % 7;
        t.tm_yday = yday
            .checked_sub(1)
            .ok_or_else(|| overflow("day of year out of range"))?;
        t.tm_isdst = dst.clamp(-1, 1);
        t.tm_gmtoff = offset;
        // Keep the backing CString alongside tm until the libc call completes.
        t.tm_zone = zone.as_ref().map_or(std::ptr::null(), |s| s.as_ptr());
        Ok((t, zone))
    }
    pub fn clock_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        match n {
            "_broken_down" | "ctime" | "localtime" | "gmtime" => {
                let ctime = n == "ctime";
                if n == "_broken_down" {
                    arity(n, args, 2, 2)?;
                } else {
                    arity(n, args, 0, 1)?;
                }
                let t = if args.first().is_none_or(V::is_none) {
                    read_clock(libc::CLOCK_REALTIME, false)?.tv_sec
                } else if let Some(x) = args[0].storage().integer() {
                    x.to_i64()
                        .ok_or_else(|| overflow("timestamp out of range"))?
                } else {
                    let v = self.real(&args[0])?;
                    if v.is_nan() {
                        return Err(value_error("Invalid value NaN"));
                    }
                    v.floor()
                        .to_i64()
                        .ok_or_else(|| overflow("timestamp out of range"))?
                };
                let t = breakdown(
                    t,
                    n == "gmtime" || n == "_broken_down" && self.truth(&args[1])?,
                )?;
                if ctime {
                    // ctime always uses English abbreviations, regardless of LC_TIME.
                    let weekday =
                        ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][t.tm_wday as usize];
                    let month = [
                        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct",
                        "Nov", "Dec",
                    ][t.tm_mon as usize];
                    return Ok(V::str(format!(
                        "{weekday} {month} {:2} {:02}:{:02}:{:02} {}",
                        t.tm_mday,
                        t.tm_hour,
                        t.tm_min,
                        t.tm_sec,
                        i64::from(t.tm_year) + 1900
                    )));
                }
                let mut fields = [
                    i64::from(t.tm_year) + 1900,
                    i64::from(t.tm_mon + 1),
                    i64::from(t.tm_mday),
                    i64::from(t.tm_hour),
                    i64::from(t.tm_min),
                    i64::from(t.tm_sec),
                    i64::from((t.tm_wday + 6) % 7),
                    i64::from(t.tm_yday + 1),
                    i64::from(t.tm_isdst),
                ]
                .map(V::int)
                .to_vec();
                fields.extend([zone(&t), V::int(t.tm_gmtoff)]);
                let values = V::tuple(fields);
                if n == "_broken_down" {
                    return Ok(values);
                }
                let module = self.import("time")?;
                return self.call_method(&module, "struct_time", &[values]);
            }
            "pthread_getcpuclockid" => {
                arity(n, args, 1, 1)?;
                // The single-thread runtime exports Linux TIDs, never raw
                // pthread pointers. Only query the live calling thread.
                let tid = self.index(&args[0])?;
                // SAFETY: no arguments or pointers are passed to gettid.
                if tid != i64::from(unsafe { libc::gettid() }) {
                    return Err(os_error(std::io::Error::from_raw_os_error(libc::ESRCH)));
                }
                let mut clock = 0;
                // SAFETY: the current pthread is live and clock is writable.
                let result =
                    unsafe { libc::pthread_getcpuclockid(libc::pthread_self(), &mut clock) };
                if result != 0 {
                    return Err(os_error(std::io::Error::from_raw_os_error(result)));
                }
                return Ok(V::int(i64::from(clock)));
            }
            "_lock_timeout" => {
                arity(n, args, 1, 1)?;
                let value = &args[0];
                if !value.storage().is_num()
                    && self.special(value, "__float__")?.is_none()
                    && self.special(value, "__index__")?.is_none()
                {
                    return Err(ty(format!(
                        "must be real number, not {}",
                        value.type_name()
                    )));
                }
                let seconds = self.real(value)?;
                if seconds.is_nan() {
                    return Err(value_error("Invalid value NaN (not a number)"));
                }
                let nanos = seconds * 1e9;
                let limit = -(i64::MIN as f64);
                if !(-limit..limit).contains(&nanos) {
                    return Err(overflow("timestamp out of range for C PyTime_t"));
                }
                return Ok(V::int(nanos.abs().ceil().copysign(nanos) as i64));
            }
            "_wait_locked" => {
                arity(n, args, 2, 2)?;
                let ns = self
                    .index(&args[1])?
                    .to_u64()
                    .ok_or_else(|| value_error("invalid lock timeout"))?;
                let limit = Duration::from_nanos(ns);
                let start = std::time::Instant::now();
                // No other Python thread can own this lock. A signal callback
                // can release it, so retest after each interrupted wait.
                loop {
                    let locked = self.call0(&args[0])?;
                    let remaining = limit.saturating_sub(start.elapsed());
                    if remaining.is_zero() || !self.truth(&locked)? {
                        return ok();
                    }
                    match crate::signals::poll(&mut [], Some(remaining)) {
                        Ok(_) => {
                            self.check_signals()?;
                            return ok();
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {
                            self.check_signals()?
                        }
                        Err(e) => return Err(os_error(e)),
                    }
                }
            }
            "_thread_id" => {
                arity(n, args, 0, 0)?;
                return Ok(V::int(i64::from(unsafe { libc::gettid() })));
            }
            "_timezone" => {
                arity(n, args, 0, 0)?;
                return timezone();
            }
            "mktime" => {
                arity(n, args, 1, 1)?;
                let (mut t, _zone) = self.civil_tuple(&args[0], false)?;
                t.tm_wday = -1;
                let v = unsafe { libc::mktime(&mut t) };
                if v == -1 && t.tm_wday == -1 {
                    return Err(overflow("mktime argument out of range"));
                }
                return Ok(V::float(v as f64));
            }
            "_format" => {
                arity(n, args, 2, 2)?;
                let (t, _zone) = self.civil_tuple(&args[1], true)?;
                // A nonempty prefix disambiguates an empty expansion from an
                // insufficient output buffer. Do not append to a trailing '%'.
                let mut result = String::new();
                for (index, chunk) in args[0].as_str()?.split('\0').enumerate() {
                    if index > 0 {
                        result.push('\0')
                    }
                    let format = CString::new(format!("!{chunk}")).unwrap();
                    let mut bytes = vec![0u8; 128.max(format.as_bytes().len() + 1)];
                    loop {
                        let used = unsafe {
                            libc::strftime(
                                bytes.as_mut_ptr().cast(),
                                bytes.len(),
                                format.as_ptr(),
                                &t,
                            )
                        };
                        if used > 0 {
                            result.push_str(&String::from_utf8_lossy(&bytes[1..used]));
                            break;
                        }
                        if bytes.len() > 1 << 23 {
                            return Err(overflow("formatted time is too large"));
                        }
                        bytes.resize(bytes.len() * 2, 0);
                    }
                }
                return Ok(V::str(result));
            }
            "sleep" => {
                arity(n, args, 1, 1)?;
                let value = &args[0];
                if !value.storage().is_num()
                    && self.special(value, "__float__")?.is_none()
                    && self.special(value, "__index__")?.is_none()
                {
                    return Err(ty(format!(
                        "a real number is required, not '{}'",
                        value.type_name()
                    )));
                }
                let seconds = self.real(value)?;
                if seconds.is_nan() {
                    return Err(value_error("Invalid value NaN"));
                }
                if seconds < 0.0 {
                    return Err(value_error("sleep length must be non-negative"));
                }
                let duration = Duration::try_from_secs_f64(seconds)
                    .map_err(|_| overflow("timestamp out of range"))?;
                if duration.as_nanos() > i64::MAX as u128 {
                    return Err(overflow("timestamp out of range"));
                }
                self.interruptible_sleep(duration)?;
                return ok();
            }
            "get_clock_info" => {
                arity(n, args, 1, 1)?;
                let (id, label) = clock(args[0].as_str()?)?;
                let attrs = V::dict();
                attrs.put("implementation", V::str(format!("clock_gettime({label})")));
                attrs.put("resolution", V::float(seconds(read_clock(id, true)?)));
                attrs.put("monotonic", V::bool(id != libc::CLOCK_REALTIME));
                attrs.put("adjustable", V::bool(id == libc::CLOCK_REALTIME));
                return Ok(V::new(Obj::Record {
                    kind: "SimpleNamespace".into(),
                    attrs,
                }));
            }
            _ => {}
        }
        let id = if n.starts_with("clock_") {
            arity(n, args, 1, 1)?;
            i32::try_from(self.index(&args[0])?).map_err(|_| overflow("clock ID out of range"))?
        } else {
            arity(n, args, 0, 0)?;
            clock(n.trim_end_matches("_ns"))?.0
        };
        let time = read_clock(id, n == "clock_getres")?;
        if n.ends_with("_ns") {
            Ok(V::big(
                BigInt::from(time.tv_sec) * 1_000_000_000 + time.tv_nsec,
            ))
        } else {
            Ok(V::float(seconds(time)))
        }
    }
}
