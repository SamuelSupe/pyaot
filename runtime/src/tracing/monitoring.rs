//! sys.monitoring uses native source-site offsets (the same units as f_lasti
//! and co_lines). There is no bytecode stream. Tool state belongs to the VM.
use super::*;
use std::collections::{HashMap, HashSet};

const EVENTS: [&str; 19] = [
    "PY_START",
    "PY_RESUME",
    "PY_RETURN",
    "PY_YIELD",
    "CALL",
    "LINE",
    "INSTRUCTION",
    "JUMP",
    "BRANCH_LEFT",
    "BRANCH_RIGHT",
    "STOP_ITERATION",
    "RAISE",
    "EXCEPTION_HANDLED",
    "PY_UNWIND",
    "PY_THROW",
    "RERAISE",
    "C_RETURN",
    "C_RAISE",
    "BRANCH",
];
pub(crate) const START: u32 = 1;
pub(crate) const RESUME: u32 = 2;
pub(crate) const RETURN: u32 = 4;
pub(crate) const YIELD: u32 = 8;
pub(crate) const CALL: u32 = 16;
pub(crate) const LINE: u32 = 32;
pub(crate) const INSTRUCTION: u32 = 64;
pub(crate) const JUMP: u32 = 128;
const LEFT: u32 = 256;
const RIGHT: u32 = 512;
pub(crate) const STOP: u32 = 1024;
pub(crate) const RAISE: u32 = 2048;
pub(crate) const HANDLED: u32 = 4096;
pub(crate) const UNWIND: u32 = 8192;
pub(crate) const THROW: u32 = 16384;
pub(crate) const RERAISE: u32 = 32768;
pub(crate) const C_RETURN: u32 = 65536;
pub(crate) const C_RAISE: u32 = 131072;
const BRANCH: u32 = 262144;

#[derive(Default)]
struct Tool {
    name: V,
    global: u32,
    local: HashMap<u32, u32>,
    callbacks: [V; 19],
    disabled: HashSet<(u32, u32, u32)>,
}

#[derive(Default)]
pub(super) struct Monitoring {
    tools: [Tool; 6],
    pub(super) active: u32,
    // Local instrumentation is invalidated lazily when a code object is
    // next entered. Its old masks remain observable until then.
    pub(crate) retired: HashMap<u32, [u32; 6]>,
    disable: V,
    missing: V,
}

fn normalize(mask: u32) -> Py<u32> {
    if mask >= BRANCH * 2 {
        return Err(value_error(format!("invalid event set {mask:#x}")));
    }
    let c = mask & (CALL | C_RETURN | C_RAISE);
    if c != 0 && c != CALL && c != CALL | C_RETURN | C_RAISE {
        return Err(value_error(
            "cannot set C_RETURN or C_RAISE events independently",
        ));
    }
    let mask = mask & !(C_RETURN | C_RAISE);
    Ok(if mask & BRANCH != 0 {
        (mask & !BRANCH) | LEFT | RIGHT
    } else {
        mask
    })
}

impl Monitoring {
    fn refresh(&mut self) {
        self.active = self.tools.iter().fold(0, |all, tool| {
            all | tool.global | tool.local.values().fold(0, |a, b| a | b)
        });
    }
    fn restart(&mut self) {
        for tool in &mut self.tools {
            tool.disabled.clear();
        }
    }
    fn summary(&self) -> V {
        let result = V::dict();
        for (index, name) in EVENTS.iter().enumerate() {
            let mut tools = 0;
            for (id, tool) in self.tools.iter().enumerate() {
                if tool.global & (1 << index) != 0 {
                    tools |= 1 << id;
                }
            }
            if tools != 0 {
                result.put(name, V::int(tools))
            }
        }
        result
    }
}

impl Vm {
    pub(crate) fn init_monitoring(&mut self, sys: &V) {
        let attrs = V::dict();
        attrs.put("__name__", V::str("sys.monitoring"));
        attrs.put("__package__", V::str("sys"));
        for (key, id) in [
            ("DEBUGGER_ID", 0),
            ("COVERAGE_ID", 1),
            ("PROFILER_ID", 2),
            ("OPTIMIZER_ID", 5),
        ] {
            attrs.put(key, V::int(id));
        }
        let events = V::dict();
        for (i, name) in EVENTS.iter().enumerate() {
            events.put(name, V::int(1 << i));
        }
        events.put("NO_EVENTS", V::int(0));
        attrs.put(
            "events",
            V::new(Obj::Record {
                kind: "SimpleNamespace".into(),
                attrs: events,
            }),
        );
        let m = &mut self.tracing.monitor;
        m.disable = V::new(Obj::Sentinel("sys.monitoring.DISABLE".into()));
        m.missing = V::new(Obj::Sentinel("sys.monitoring.MISSING".into()));
        attrs.put("DISABLE", m.disable.clone());
        attrs.put("MISSING", m.missing.clone());
        for n in [
            "use_tool_id",
            "clear_tool_id",
            "free_tool_id",
            "get_tool",
            "register_callback",
            "get_events",
            "set_events",
            "get_local_events",
            "set_local_events",
            "restart_events",
            "_all_events",
        ] {
            attrs.put(n, V::native(format!("sys.monitoring.{n}")));
        }
        let module = V::new(Obj::Module {
            name: "sys.monitoring".into(),
            attrs,
            class: RefCell::default(),
        });
        sys.put("monitoring", module.clone());
        self.modules.put("sys.monitoring", module);
    }

    pub(crate) fn monitoring_op(&mut self, n: &str, args: &[V], kw: &Kw) -> Py {
        no_kw(n, kw)?;
        let count = match n {
            "restart_events" | "_all_events" => 0,
            "get_tool" | "clear_tool_id" | "free_tool_id" | "get_events" => 1,
            "use_tool_id" | "set_events" | "get_local_events" => 2,
            "register_callback" | "set_local_events" => 3,
            _ => return Err(unsupported(n)),
        };
        arity(n, args, count, count)?;
        if n == "restart_events" {
            self.tracing.monitor.restart();
            return ok();
        }
        if n == "_all_events" {
            return Ok(self.tracing.monitor.summary());
        }
        let id = self.process_int(&args[0])?;
        if !(0..6).contains(&id) {
            return Err(value_error(format!(
                "invalid tool {id} (must be between 0 and 5)"
            )));
        }
        let id = id as usize;
        let local = if matches!(n, "get_local_events" | "set_local_events") {
            let Some(Obj::Code { index, .. }) = args[1].obj() else {
                return Err(ty("code must be a code object"));
            };
            Some(*index)
        } else {
            None
        };
        let event = match n {
            "register_callback" => {
                let event = self.process_int(&args[1])? as u32;
                if !event.is_power_of_two() || event > BRANCH {
                    return Err(value_error(
                        "The callback can only be set for one event at a time",
                    ));
                }
                self.audit("sys.monitoring.register_callback", &args[2..])?;
                event
            }
            "set_events" | "set_local_events" => {
                normalize(self.process_int(args.last().unwrap())? as u32)?
            }
            _ => 0,
        };
        let monitor = &mut self.tracing.monitor;
        let tool = &mut monitor.tools[id];
        match n {
            "get_tool" => return Ok(tool.name.clone()),
            "get_events" => return Ok(V::int(tool.global.into())),
            "get_local_events" => {
                let code = local.unwrap();
                let stale = monitor.retired.get(&code).map_or(0, |events| events[id]);
                return Ok(V::int(
                    tool.local.get(&code).copied().unwrap_or(stale).into(),
                ));
            }
            "use_tool_id" => {
                if args[1].text().is_none() {
                    return Err(value_error("tool name must be a str"));
                }
                if !tool.name.is_none() {
                    return Err(value_error(format!("tool {id} is already in use")));
                }
                tool.name = args[1].clone();
            }
            "free_tool_id" | "clear_tool_id" => {
                let name = if n == "clear_tool_id" {
                    tool.name.clone()
                } else {
                    V::NONE
                };
                for (code, events) in tool.local.drain() {
                    monitor.retired.entry(code).or_default()[id] = events;
                }
                *tool = Tool {
                    name,
                    ..Default::default()
                };
            }
            "register_callback" => {
                return Ok(std::mem::replace(
                    &mut tool.callbacks[event.trailing_zeros() as usize],
                    args[2].clone(),
                ));
            }
            _ => {
                if tool.name.is_none() {
                    return Err(value_error(format!("tool {id} is not in use")));
                }
                if let Some(code) = local {
                    if let Some(old) = monitor.retired.get_mut(&code) {
                        old[id] = 0;
                    }
                    if event == 0 {
                        tool.local.remove(&code);
                    } else {
                        tool.local.insert(code, event);
                    }
                } else {
                    tool.global = event;
                }
                tool.disabled.clear();
            }
        }
        monitor.refresh();
        ok()
    }
}

impl Vm {
    #[inline]
    pub(crate) fn reset_local_monitoring(&mut self, code: u32) {
        if !self.tracing.monitor.retired.is_empty() {
            self.tracing.monitor.retired.remove(&code);
        }
    }
    #[inline]
    pub(crate) fn monitor_event(&mut self, event: u32, extra: &[V]) -> Py<()> {
        let enabled = if matches!(event, C_RETURN | C_RAISE) {
            CALL
        } else {
            event
        };
        if self.tracing.monitors(enabled)
            && let Some(frame) = self.stack.last()
        {
            self.monitor_at(event, enabled, frame.position, extra)?;
        }
        Ok(())
    }

    fn monitor_at(&mut self, event: u32, enabled: u32, position: u32, extra: &[V]) -> Py<()> {
        let (index, position) = self.trace_site(position);
        if index + 1 != self.stack.len()
            && matches!(
                event,
                START | RETURN | YIELD | THROW | RESUME | UNWIND | RAISE
            )
        {
            return Ok(());
        }
        let code = self.stack[index].code;
        // Exception events are per code object. Instrumented events can
        // instead be disabled independently at every source site.
        let key = (
            code,
            if matches!(event, RAISE | HANDLED | UNWIND | THROW | RERAISE) {
                0
            } else {
                position
            },
            event,
        );
        let mut args = Vec::new();
        for id in (0..6).rev() {
            let tool = &self.tracing.monitor.tools[id];
            if (tool.global | tool.local.get(&code).copied().unwrap_or(0)) & enabled == 0
                || tool.disabled.contains(&key)
            {
                continue;
            }
            let mut callback = tool.callbacks[event.trailing_zeros() as usize].clone();
            let legacy = callback.is_none() && matches!(event, LEFT | RIGHT);
            if legacy {
                callback = tool.callbacks[BRANCH.trailing_zeros() as usize].clone();
            }
            if callback.is_none() {
                continue;
            }
            if args.is_empty() {
                let at = if event == LINE {
                    i64::from(self.program.functions[code as usize].positions[position as usize][0])
                } else {
                    i64::from(position) * 2
                };
                args.reserve(2 + extra.len());
                args.push(self.code_object(code));
                args.push(V::int(at));
                args.extend_from_slice(extra);
            }
            self.tracing.busy = true;
            let previous = std::mem::replace(&mut self.stack[index].position, position);
            let result = self.call(&callback, &args, &Kw::new());
            self.stack[index].position = previous;
            self.tracing.busy = false;
            if result?.identical(&self.tracing.monitor.disable) {
                let disabled = &mut self.tracing.monitor.tools[id].disabled;
                disabled.insert(key);
                if legacy {
                    disabled.insert((code, position, if event == LEFT { RIGHT } else { LEFT }));
                }
            }
        }
        Ok(())
    }

    #[inline]
    pub(crate) fn monitor_branch(&mut self, edge: u32, left: bool) -> Py<()> {
        if edge == 0 || !self.tracing.monitors(LEFT | RIGHT) {
            return Ok(());
        }
        let code = self.stack.last().unwrap().code;
        let [from, _, to] =
            self.program.functions[code as usize].edges[(edge - u32::from(left)) as usize];
        let event = if left { LEFT } else { RIGHT };
        let (_, to) = self.trace_site(to);
        self.monitor_at(event, event, from, &[V::int(i64::from(to) * 2)])
    }

    // Observe explicit source calls only. Rust helpers that invoke an
    // iterator or descriptor internally are not new CALL sites.
    #[inline]
    pub(crate) fn monitored_call(&mut self, f: &V, args: &[V], kw: &Kw, expanded: bool) -> Py {
        if !self.tracing.monitors(CALL) {
            return self.call_site(f, args, kw, expanded);
        }
        let (target, first) = match f.obj() {
            Some(Obj::Bound(fun, owner)) if !expanded => (fun, owner),
            _ => (f, args.first().unwrap_or(&self.tracing.monitor.missing)),
        };
        let extra = [target.clone(), first.clone()];
        let python = matches!(f.obj(), Some(Obj::Function(_)))
            || matches!(f.obj(),Some(Obj::Bound(inner,_)) if matches!(inner.obj(),Some(Obj::Function(_))));
        self.monitor_event(CALL, &extra)?;
        let result = self.call_site(f, args, kw, expanded);
        if !python {
            self.monitor_event(if result.is_ok() { C_RETURN } else { C_RAISE }, &extra)?;
        }
        result
    }

    pub(crate) fn monitor_enter(&mut self, fr: &Frame, pc: u32) -> Py<()> {
        if let Err(e) = &fr.incoming {
            self.monitor_event(THROW, std::slice::from_ref(e))?;
            if !fr.suspended_on.is_none() && e.is_err("GeneratorExit") {
                self.monitor_event(LINE, &[])?;
            }
        } else {
            self.monitor_event(if pc == 0 { START } else { RESUME }, &[])?;
        }
        self.trace_event("call", &V::NONE)
    }
    pub(crate) fn monitor_leave(&mut self, fr: &Frame, ret: &V) -> Py<()> {
        if ret.id() == abi::ERROR {
            self.monitor_event(UNWIND, std::slice::from_ref(&fr.pending))?;
            self.trace_event("return", &V::NONE)
        } else {
            self.monitor_event(
                if fr.pc == 0 { RETURN } else { YIELD },
                std::slice::from_ref(ret),
            )?;
            self.trace_event("return", ret)
        }
    }
}
