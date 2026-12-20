//! Linux scheduling interfaces. CPU sets grow beyond the fixed-size
//! cpu_set_t when the kernel exposes more than CPU_SETSIZE CPUs.
use super::*;
use std::{io, mem::MaybeUninit};

pub(super) const NAMES: &str = "sched_yield sched_getscheduler sched_setscheduler sched_getparam sched_setparam sched_get_priority_max sched_get_priority_min sched_rr_get_interval sched_getaffinity sched_setaffinity getpriority setpriority";
const WORD: usize = usize::BITS as usize;

pub(super) fn init(attrs: &V) {
    export(attrs, "os", NAMES);
    for (name, value) in [
        ("SCHED_BATCH", 3),
        ("SCHED_DEADLINE", 6),
        ("SCHED_FIFO", 1),
        ("SCHED_IDLE", 5),
        ("SCHED_NORMAL", 0),
        ("SCHED_OTHER", 0),
        ("SCHED_RESET_ON_FORK", 0x4000_0000),
        ("SCHED_RR", 2),
        ("PRIO_PROCESS", 0),
        ("PRIO_PGRP", 1),
        ("PRIO_USER", 2),
    ] {
        attrs.put(name, V::int(value));
    }
}

fn checked(result: i32) -> Py<i32> {
    if result < 0 {
        return Err(os_error(io::Error::last_os_error()));
    }
    Ok(result)
}
fn int(vm: &mut Vm, value: &V) -> Py<i32> {
    i32::try_from(vm.index(value)?).map_err(|_| overflow("value out of range for C int"))
}

impl Vm {
    pub(super) fn schedule_param(&mut self, value: &V) -> Py<libc::sched_param> {
        let cls = self.os_record_class("sched_param")?;
        if !self.default_isinstance(value, &cls)? {
            return Err(ty("must have a sched_param object"));
        }
        let priority = self.get_attr(value, "sched_priority")?;
        Ok(libc::sched_param {
            sched_priority: int(self, &priority)?,
        })
    }
    fn affinity(&mut self, pid: i32, cpus: Option<&V>) -> Py {
        let mut bits = vec![0usize; size_of::<libc::cpu_set_t>() / size_of::<usize>()];
        if let Some(cpus) = cpus {
            for cpu in self.collect_iter(cpus)? {
                let cpu = usize::try_from(self.index(&cpu)?)
                    .map_err(|_| value_error("negative CPU number"))?;
                if cpu > i32::MAX as usize - WORD {
                    return Err(overflow("CPU number too large"));
                }
                let index = cpu / WORD;
                if index >= bits.len() {
                    bits.py_reserve(index + 1 - bits.len())?;
                    bits.resize(index + 1, 0)
                }
                bits[index] |= 1 << (cpu % WORD);
            }
            // SAFETY: the Linux cpumask consists of native words and we
            // provide the actual length in bytes, not a fixed struct length.
            checked(unsafe {
                libc::sched_setaffinity(pid, size_of_val(bits.as_slice()), bits.as_ptr().cast())
            })?;
            return ok();
        }
        loop {
            let status = unsafe {
                libc::sched_getaffinity(pid, size_of_val(bits.as_slice()), bits.as_mut_ptr().cast())
            };
            if status == 0 {
                break;
            }
            let e = io::Error::last_os_error();
            if e.raw_os_error() != Some(libc::EINVAL) || bits.len() >= (1 << 20) {
                return Err(os_error(e));
            }
            bits.resize(bits.len() * 2, 0);
        }
        let mut values = vec![];
        for (i, mut word) in bits.into_iter().enumerate() {
            while word != 0 {
                values.push(V::int((i * WORD + word.trailing_zeros() as usize) as i64));
                word &= word - 1;
            }
        }
        self.construct("set", &[V::list(values)], &Kw::new())
    }

    pub(super) fn schedule_call(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        let count = match n {
            "sched_yield" => 0,
            "sched_setscheduler" | "setpriority" => 3,
            "sched_setparam" | "sched_setaffinity" | "getpriority" => 2,
            _ => 1,
        };
        arity(n, args, count, count)?;
        if n == "sched_yield" {
            checked(unsafe { libc::sched_yield() })?;
            return ok();
        }
        let id = int(self, &args[0])?;
        match n {
            "getpriority" | "setpriority" => {
                let who = int(self, &args[1])? as u32;
                if n == "getpriority" {
                    // A priority of -1 is valid with errno left clear.
                    let value = unsafe {
                        *libc::__errno_location() = 0;
                        libc::getpriority(id as u32, who)
                    };
                    if value == -1 {
                        let e = io::Error::last_os_error();
                        if e.raw_os_error() != Some(0) {
                            return Err(os_error(e));
                        }
                    }
                    return Ok(V::int(value.into()));
                }
                let priority = int(self, &args[2])?;
                checked(unsafe { libc::setpriority(id as u32, who, priority) })?;
                ok()
            }
            "sched_getaffinity" | "sched_setaffinity" => self.affinity(id, args.get(1)),
            "sched_rr_get_interval" => {
                let mut t = MaybeUninit::<libc::timespec>::uninit();
                // SAFETY: a successful call initializes the entire timespec.
                checked(unsafe { libc::sched_rr_get_interval(id, t.as_mut_ptr()) })?;
                let t = unsafe { t.assume_init() };
                Ok(V::float(t.tv_sec as f64 + t.tv_nsec as f64 / 1e9))
            }
            "sched_getparam" => {
                let mut param = MaybeUninit::<libc::sched_param>::uninit();
                // SAFETY: the kernel fills sched_priority on success.
                checked(unsafe { libc::sched_getparam(id, param.as_mut_ptr()) })?;
                let param = unsafe { param.assume_init() };
                let cls = self.os_record_class("sched_param")?;
                self.call1(&cls, &V::int(param.sched_priority.into()))
            }
            "sched_setscheduler" | "sched_setparam" => {
                let value = args.last().unwrap();
                let param = self.schedule_param(value)?;
                let policy = if n == "sched_setscheduler" {
                    Some(int(self, &args[1])?)
                } else {
                    None
                };
                // SAFETY: param is live until the call returns.
                checked(unsafe {
                    if let Some(policy) = policy {
                        libc::sched_setscheduler(id, policy, &param)
                    } else {
                        libc::sched_setparam(id, &param)
                    }
                })?;
                ok()
            }
            _ => {
                let rc = unsafe {
                    match n {
                        "sched_getscheduler" => libc::sched_getscheduler(id),
                        "sched_get_priority_max" => libc::sched_get_priority_max(id),
                        _ => libc::sched_get_priority_min(id),
                    }
                };
                Ok(V::int(checked(rc)?.into()))
            }
        }
    }
}
