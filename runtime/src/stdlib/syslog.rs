//! Linux process logging. libc borrows the ident pointer after openlog,
//! so keep the previous allocation alive until closelog has returned.
use super::*;
use std::ffi::CString;

#[derive(Default)]
pub(crate) struct Log {
    active: bool,
    ident: Option<CString>,
}

impl Log {
    fn close(&mut self) {
        if self.active {
            // SAFETY: the retained identifier is still valid here.
            unsafe { libc::closelog() }
            self.active = false;
            self.ident = None;
        }
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        self.close()
    }
}

pub fn init(attrs: &V) {
    export(
        attrs,
        "syslog",
        "openlog closelog syslog setlogmask LOG_MASK LOG_UPTO",
    );
    macro_rules! constants {
        ($($name:ident),*)=>{$(attrs.put(stringify!($name),V::int(i64::from(libc::$name)));)*};
    }
    constants!(
        LOG_EMERG,
        LOG_ALERT,
        LOG_CRIT,
        LOG_ERR,
        LOG_WARNING,
        LOG_NOTICE,
        LOG_INFO,
        LOG_DEBUG,
        LOG_PID,
        LOG_CONS,
        LOG_NDELAY,
        LOG_ODELAY,
        LOG_NOWAIT,
        LOG_PERROR,
        LOG_KERN,
        LOG_USER,
        LOG_MAIL,
        LOG_DAEMON,
        LOG_AUTH,
        LOG_LPR,
        LOG_SYSLOG,
        LOG_CRON,
        LOG_UUCP,
        LOG_NEWS,
        LOG_AUTHPRIV,
        LOG_FTP,
        LOG_LOCAL0,
        LOG_LOCAL1,
        LOG_LOCAL2,
        LOG_LOCAL3,
        LOG_LOCAL4,
        LOG_LOCAL5,
        LOG_LOCAL6,
        LOG_LOCAL7
    );
}

fn program_name(vm: &Vm) -> Option<V> {
    let argv = vm.modules.attr("sys")?.attrs()?.attr("argv")?;
    let arg = argv.as_list().ok()?.borrow().first()?.clone();
    let text = arg.text().filter(|s| !s.is_empty())?;
    Some(V::str(text.rsplit('/').next()?))
}

fn open(vm: &mut Vm, ident: Option<V>, option: i64, facility: i64) -> Py {
    let name = ident.or_else(|| program_name(vm));
    let bytes = name
        .as_ref()
        .map(|obj| codec::encode(obj.as_str()?, "utf-8", "strict"))
        .transpose()?;
    // The ident is a Unicode argument, passed to libc as a C string. The
    // audit hook receives the original value, including any embedded NUL.
    let storage = bytes.map(|mut data| {
        if let Some(end) = data.iter().position(|b| *b == 0) {
            data.truncate(end)
        }
        CString::new(data).expect("truncated at first NUL")
    });
    vm.audit(
        "syslog.openlog",
        &[name.unwrap_or_default(), V::int(option), V::int(facility)],
    )?;
    vm.system_log.close();
    vm.system_log.ident = storage;
    let ptr = vm
        .system_log
        .ident
        .as_ref()
        .map_or(std::ptr::null(), |s| s.as_ptr());
    // SAFETY: the allocation stays live in Log, also across repeated calls.
    unsafe { libc::openlog(ptr, option as i32, facility as i32) }
    vm.system_log.active = true;
    ok()
}

pub fn call(vm: &mut Vm, name: &str, args: &[V], kw: &Kw) -> Py {
    if name == "openlog" {
        let [ident, option, facility] =
            named(name, args, kw, ["ident", "logoption", "facility"], 0)?;
        let option = option.map(|v| vm.index(v)).transpose()?.unwrap_or(0);
        let facility = facility
            .map(|v| vm.index(v))
            .transpose()?
            .unwrap_or(libc::LOG_USER.into());
        return open(vm, ident.cloned(), option, facility);
    }
    no_kw(name, kw)?;
    match name {
        "closelog" => {
            arity(name, args, 0, 0)?;
            vm.audit("syslog.closelog", &[])?;
            vm.system_log.close();
            ok()
        }
        "syslog" => {
            arity(name, args, 1, 2)?;
            let priority = if args.len() == 2 {
                vm.process_int(&args[0])?
            } else {
                libc::LOG_INFO
            };
            let message = args.last().unwrap();
            let bytes = codec::encode(message.as_str()?, "utf-8", "strict")?;
            let text = CString::new(bytes).map_err(|_| value_error("embedded null character"))?;
            vm.audit("syslog.syslog", &[V::int(priority.into()), message.clone()])?;
            if !vm.system_log.active {
                open(vm, None, 0, libc::LOG_USER.into())?;
            }
            // SAFETY: never interpret a user string as a format string.
            unsafe { libc::syslog(priority, c"%s".as_ptr(), text.as_ptr()) }
            ok()
        }
        "setlogmask" => {
            arity(name, args, 1, 1)?;
            let mask = vm.index(&args[0])?;
            vm.audit("syslog.setlogmask", &[V::int(mask)])?;
            // SAFETY: the system call takes only an integer mask.
            Ok(V::int(unsafe { libc::setlogmask(mask as i32) }.into()))
        }
        "LOG_MASK" | "LOG_UPTO" => {
            arity(name, args, 1, 1)?;
            let pri = vm.index(&args[0])? as u32;
            let mask = if name == "LOG_MASK" {
                1i32.wrapping_shl(pri)
            } else {
                1i32.wrapping_shl(pri.wrapping_add(1)).wrapping_sub(1)
            };
            Ok(V::int(mask.into()))
        }
        _ => Err(unsupported(name)),
    }
}
