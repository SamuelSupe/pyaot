//! Re-entrant single-threaded FIFO. No borrow crosses a Python conversion or a
//! possible finalizer. Other threads cannot access reference-counted guest values.
use super::*;
use std::collections::VecDeque;
use std::time::Duration;

impl Vm {
    pub fn init_queue(&mut self) {
        self.define_type("SimpleQueue", &["object"], false);
        self.define_type("Empty", &["Exception"], false);
        for name in ["SimpleQueue", "Empty"] {
            self.classes[name]
                .attrs()
                .unwrap()
                .put("__module__", V::str("_queue"));
        }
    }
    pub fn queue_method(
        &mut self,
        queue: &RefCell<VecDeque<V>>,
        n: &str,
        args: &[V],
        kw: &Kw,
    ) -> Py {
        match n {
            "empty" | "qsize" => {
                no_kw(n, kw)?;
                arity(n, args, 0, 0)?;
                let size = queue.borrow().len();
                Ok(if n == "empty" {
                    V::bool(size == 0)
                } else {
                    V::int(size as i64)
                })
            }
            "put" | "put_nowait" => {
                let item = if n == "put" {
                    named(n, args, kw, ["item", "block", "timeout"], 1)?[0]
                } else {
                    named(n, args, kw, ["item"], 1)?[0]
                };
                queue.borrow_mut().push_back(item.unwrap().clone());
                ok()
            }
            "get" | "get_nowait" => {
                let (block, timeout) = if n == "get" {
                    let [block, timeout] = named(n, args, kw, ["block", "timeout"], 0)?;
                    (
                        block.map(|b| self.truth(b)).transpose()?.unwrap_or(true),
                        timeout,
                    )
                } else {
                    no_kw(n, kw)?;
                    arity(n, args, 0, 0)?;
                    (false, None)
                };
                let wait = if block {
                    if let Some(limit) = timeout.filter(|v| !v.is_none()) {
                        let seconds = self.real(limit)?;
                        if seconds.is_nan() {
                            return Err(value_error("Invalid value NaN (not a number)"));
                        }
                        if seconds < 0.0 {
                            return Err(value_error("'timeout' must be a non-negative number"));
                        }
                        if seconds > i64::MAX as f64 / 1e9 {
                            return Err(overflow("timeout value is too large"));
                        }
                        Some(Duration::from_secs_f64(seconds))
                    } else {
                        None
                    }
                } else {
                    Some(Duration::ZERO)
                };
                if let Some(value) = queue.borrow_mut().pop_front() {
                    return Ok(value);
                }
                let Some(wait) = wait else {
                    return Err(err(
                        "RuntimeError",
                        "wait would block the single execution thread",
                    ));
                };
                if !wait.is_zero() {
                    std::thread::sleep(wait)
                }
                Err(Fault::make("Empty", self.classes["Empty"].clone(), vec![]))
            }
            _ => Err(ty("invalid SimpleQueue method")),
        }
    }
}
