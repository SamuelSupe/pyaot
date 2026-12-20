//! Linux getrusage and process limits. Infinite values are unsigned rlim_t
//! sentinels, never passed through a signed machine integer.
use super::*;
use std::io::Error;

pub fn init(attrs: &V) {
    export(
        attrs,
        "_resource",
        "getrlimit setrlimit prlimit getpagesize usage",
    );
    macro_rules! constants{($($key:ident),*)=>{$(attrs.put(stringify!($key),V::int(libc::$key as i64));)*}}
    constants!(
        RLIMIT_AS,
        RLIMIT_CORE,
        RLIMIT_CPU,
        RLIMIT_DATA,
        RLIMIT_FSIZE,
        RLIMIT_MEMLOCK,
        RLIMIT_MSGQUEUE,
        RLIMIT_NICE,
        RLIMIT_NOFILE,
        RLIMIT_NPROC,
        RLIMIT_RSS,
        RLIMIT_RTPRIO,
        RLIMIT_RTTIME,
        RLIMIT_SIGPENDING,
        RLIMIT_STACK,
        RUSAGE_SELF,
        RUSAGE_CHILDREN,
        RUSAGE_THREAD
    );
    attrs.put("RLIMIT_OFILE", V::int(libc::RLIMIT_NOFILE as i64));
    for name in ["RLIM_INFINITY", "RLIM_SAVED_CUR", "RLIM_SAVED_MAX"] {
        attrs.put(name, V::big(libc::RLIM_INFINITY.into()))
    }
}
fn number(vm: &mut Vm, x: &V) -> Py<u64> {
    let limit = vm.index_integer(x)?;
    if limit == BigInt::from(-1) {
        vm.warn(
            "DeprecationWarning",
            "Use resource.RLIM_INFINITY instead of -1 for infinite limits",
            1,
        )?;
        return Ok(libc::RLIM_INFINITY);
    }
    limit
        .to_u64()
        .ok_or_else(|| value_error("current limit exceeds maximum limit"))
}
fn limit(vm: &mut Vm, x: &V) -> Py<u32> {
    let n = vm.index(x)?;
    if !(0..=libc::RLIMIT_RTTIME as i64).contains(&n) {
        return Err(value_error("invalid resource specified"));
    }
    Ok(n as u32)
}
pub(super) fn usage_values(r: &libc::rusage) -> V {
    let seconds = |v: libc::timeval| V::float(v.tv_sec as f64 + v.tv_usec as f64 / 1e6);
    let mut values = vec![seconds(r.ru_utime), seconds(r.ru_stime)];
    values.extend(
        [
            r.ru_maxrss,
            r.ru_ixrss,
            r.ru_idrss,
            r.ru_isrss,
            r.ru_minflt,
            r.ru_majflt,
            r.ru_nswap,
            r.ru_inblock,
            r.ru_oublock,
            r.ru_msgsnd,
            r.ru_msgrcv,
            r.ru_nsignals,
            r.ru_nvcsw,
            r.ru_nivcsw,
        ]
        .map(V::int),
    );
    V::tuple(values)
}
fn limits(vm: &mut Vm, value: &V) -> Py<libc::rlimit> {
    let pair = vm.collect_iter(value)?;
    let [low, high] = pair.as_slice() else {
        return Err(value_error("expected a tuple of 2 integers"));
    };
    Ok(libc::rlimit {
        rlim_cur: number(vm, low)?,
        rlim_max: number(vm, high)?,
    })
}
pub fn call(vm: &mut Vm, name: &str, args: &[V], kw: &Kw) -> Py {
    no_kw(name, kw)?;
    let count = match name {
        "getpagesize" => 0,
        "setrlimit" | "prlimit" => 2,
        _ => 1,
    };
    arity(name, args, count, count + usize::from(name == "prlimit"))?;
    match name {
        "getpagesize" => {
            // SAFETY: this sysconf selector takes no extra arguments.
            Ok(V::int(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }))
        }
        "prlimit" => {
            let pid =
                i32::try_from(vm.index(&args[0])?).map_err(|_| overflow("pid out of range"))?;
            let kind = limit(vm, &args[1])?;
            let value = args.get(2).cloned().unwrap_or_default();
            vm.audit(
                "resource.prlimit",
                &[V::int(pid.into()), V::int(kind.into()), value.clone()],
            )?;
            let change = if value.is_none() {
                None
            } else {
                Some(limits(vm, &value)?)
            };
            let new = change.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
            let mut old = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            // SAFETY: old and the optional new limit are live for the call.
            if unsafe { libc::prlimit(pid, kind, new, &mut old) } != 0 {
                let e = Error::last_os_error();
                return Err(if e.raw_os_error() == Some(libc::EINVAL) {
                    value_error("current limit exceeds maximum limit")
                } else {
                    os_error(e)
                });
            }
            Ok(V::tuple(vec![
                V::big(old.rlim_cur.into()),
                V::big(old.rlim_max.into()),
            ]))
        }
        "getrlimit" => {
            let kind = limit(vm, &args[0])?;
            let mut r = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            // SAFETY: r points to a writable rlimit.
            if unsafe { libc::getrlimit(kind, &mut r) } != 0 {
                return Err(os_error(Error::last_os_error()));
            }
            Ok(V::tuple(vec![
                V::big(r.rlim_cur.into()),
                V::big(r.rlim_max.into()),
            ]))
        }
        "setrlimit" => {
            let kind = limit(vm, &args[0])?;
            let r = limits(vm, &args[1])?;
            vm.audit("resource.setrlimit", args)?;
            // SAFETY: the kernel copies r during the call.
            if unsafe { libc::setrlimit(kind, &r) } != 0 {
                let e = Error::last_os_error();
                return Err(match e.raw_os_error() {
                    Some(libc::EINVAL) => value_error("current limit exceeds maximum limit"),
                    Some(libc::EPERM) => value_error("not allowed to raise maximum limit"),
                    _ => os_error(e),
                });
            }
            ok()
        }
        "usage" => {
            let who = i32::try_from(vm.index(&args[0])?)
                .map_err(|_| value_error("invalid who parameter"))?;
            let mut r = std::mem::MaybeUninit::<libc::rusage>::uninit();
            // SAFETY: getrusage initializes the output on success.
            if unsafe { libc::getrusage(who, r.as_mut_ptr()) } != 0 {
                return Err(value_error("invalid who parameter"));
            }
            // SAFETY: success checked above.
            let r = unsafe { r.assume_init() };
            Ok(usage_values(&r))
        }
        _ => Err(ty("unknown resource function")),
    }
}
