//! SQLite calls these hooks synchronously on the calling thread. Long-lived
//! registrations carry numeric IDs only. The Python-side registry remains
//! visible to the cycle collector, including closures capturing a connection.
use super::*;
use std::panic::{AssertUnwindSafe, catch_unwind};

struct Context<'a> {
    vm: &'a mut Vm,
    dispatcher: &'a V,
    db: *mut sqlite3,
    failure: Option<V>,
}
thread_local! {static ACTIVE:Cell<*mut c_void>=const{Cell::new(ptr::null_mut())};}
struct Restore(*mut c_void);
impl Drop for Restore {
    fn drop(&mut self) {
        ACTIVE.set(self.0)
    }
}

pub(super) fn scope(vm: &mut Vm, db: &Rc<Database>, dispatcher: &V, op: &str, args: &[V]) -> Sql {
    if dispatcher.is_none()
        || !matches!(
            op,
            "step" | "prepare" | "reset" | "blob" | "serialize" | "deserialize" | "copy_pages"
        )
    {
        return run(db, op, args);
    }
    let mut current = Context {
        vm,
        dispatcher,
        db: db.live()?,
        failure: None,
    };
    let restore = Restore(ACTIVE.replace(ptr::from_mut(&mut current).cast()));
    db.active.set(db.active.get() + 1);
    let result = run(db, op, args);
    db.active.set(db.active.get() - 1);
    drop(restore);
    if let Some(value) = current.failure {
        return Err(Issue::Python(value));
    }
    result
}

// A callback temporarily removes the active borrow. A nested query receives
// a fresh Context, so even a reentrant SQL function never aliases &mut Vm.
fn invoke<T>(owner: *mut sqlite3, f: impl FnOnce(&mut Context<'_>) -> T) -> Option<T> {
    let pointer = ACTIVE.replace(ptr::null_mut());
    if pointer.is_null() {
        return None;
    }
    let _restore = Restore(pointer);
    // SAFETY: scope installed the stack pointer before entering SQLite,
    // restores it on all exits, and no copy is retained by the C library.
    let current = unsafe { &mut *pointer.cast::<Context<'_>>() };
    if !owner.is_null() && owner != current.db {
        return None;
    }
    catch_unwind(AssertUnwindSafe(|| f(current))).ok()
}

impl Context<'_> {
    fn call(&mut self, kind: &str, id: i64, group: i64, args: Vec<V>) -> Py {
        self.vm.call(
            self.dispatcher,
            &[V::str(kind), V::int(id), V::int(group), V::tuple(args)],
            &Kw::new(),
        )
    }
}

type ContextPtr = *mut sqlite3_context;
type Values = *mut *mut sqlite3_value;
type User = *mut c_void;

unsafe fn argument(value: *mut sqlite3_value) -> Py {
    // SAFETY: sqlite3_value handles belong to this callback. The result
    // owns all bytes and strings before the callback can execute other SQL.
    unsafe {
        Ok(match sqlite3_value_type(value) {
            SQLITE_INTEGER => V::int(sqlite3_value_int64(value)),
            SQLITE_FLOAT => V::float(sqlite3_value_double(value)),
            SQLITE_BLOB => V::bytes(copy_bytes(
                sqlite3_value_blob(value),
                sqlite3_value_bytes(value),
            )),
            SQLITE_TEXT => {
                let bytes =
                    copy_bytes(sqlite3_value_text(value).cast(), sqlite3_value_bytes(value));
                V::str(codec::decode(&bytes, "utf-8", "strict")?)
            }
            _ => V::NONE,
        })
    }
}
unsafe fn result(ctx: ContextPtr, value: &V) -> Py<()> {
    let v = value.storage();
    // SAFETY: SQLite copies all transient buffers before the call returns.
    unsafe {
        if v.is_none() {
            sqlite3_result_null(ctx)
        } else if v.is_int() {
            if let Some(x) = v.integer().and_then(|x| x.to_i64()) {
                sqlite3_result_int64(ctx, x)
            } else {
                sqlite3_result_error_toobig(ctx)
            }
        } else if v.is_float() {
            sqlite3_result_double(ctx, v.as_f64()?)
        } else if let Some(text) = v.text() {
            let bytes = codec::encode(text, "utf-8", "strict")?;
            sqlite3_result_text64(
                ctx,
                bytes.as_ptr().cast(),
                bytes.len() as u64,
                SQLITE_TRANSIENT(),
                SQLITE_UTF8 as u8,
            )
        } else {
            let bytes = methods::binary::bytes_data(v)?;
            sqlite3_result_blob64(
                ctx,
                bytes.as_ptr().cast(),
                bytes.len() as u64,
                SQLITE_TRANSIENT(),
            )
        }
    }
    Ok(())
}
unsafe fn function(ctx: ContextPtr, n: i32, values: Values, kind: &str) {
    // SAFETY: arguments come from the synchronous xFunc/xStep/xFinal hooks.
    let db = unsafe { sqlite3_context_db_handle(ctx) };
    let status = invoke(db, |scope| -> Py<()> {
        unsafe {
            let token = sqlite3_user_data(ctx).addr() as i64;
            let mut group = 0i64;
            if kind != "call" {
                let storage =
                    sqlite3_aggregate_context(ctx, if kind == "finalize" { 0 } else { 1 });
                if storage.is_null() {
                    if kind == "finalize" {
                        sqlite3_result_null(ctx)
                    } else {
                        sqlite3_result_error_nomem(ctx)
                    }
                    return Ok(());
                }
                group = storage.addr() as i64;
            }
            let mut args = Vec::with_capacity(n as usize);
            for i in 0..n as usize {
                args.push(argument(*values.add(i))?)
            }
            let value = scope.call(kind, token, group, args)?;
            if !matches!(kind, "step" | "inverse") {
                result(ctx, &value)?
            }
        }
        Ok(())
    });
    if matches!(status, Some(Ok(()))) {
        return;
    }
    // SQLite consumes the error string before returning. Retain the Python
    // exception only for this call, including nested callback failures.
    let error = status.and_then(Result::err);
    unsafe {
        if error.as_ref().is_some_and(|e| e.is_err("MemoryError")) {
            sqlite3_result_error_nomem(ctx);
        } else if error.as_ref().is_some_and(|e| e.is_err("OverflowError")) {
            sqlite3_result_error_toobig(ctx);
        } else {
            let detail = error.and_then(|e| e.attrs()?.attr("_sqlite_message"));
            let msg = detail
                .as_ref()
                .and_then(V::text)
                .unwrap_or("user-defined function raised exception");
            sqlite3_result_error(
                ctx,
                msg.as_ptr().cast(),
                msg.len().min(i32::MAX as usize) as i32,
            );
        }
    }
}
unsafe extern "C" fn scalar(c: ContextPtr, n: i32, v: Values) {
    unsafe { function(c, n, v, "call") }
}
unsafe extern "C" fn step(c: ContextPtr, n: i32, v: Values) {
    unsafe { function(c, n, v, "step") }
}
unsafe extern "C" fn inverse(c: ContextPtr, n: i32, v: Values) {
    unsafe { function(c, n, v, "inverse") }
}
unsafe extern "C" fn value(c: ContextPtr) {
    unsafe { function(c, 0, ptr::null_mut(), "value") }
}
unsafe extern "C" fn finalize(c: ContextPtr) {
    unsafe { function(c, 0, ptr::null_mut(), "finalize") }
}

unsafe extern "C" fn compare(
    id: User,
    n1: i32,
    p1: *const c_void,
    n2: i32,
    p2: *const c_void,
) -> i32 {
    invoke(ptr::null_mut(), |scope| {
        // SAFETY: both input buffers have the lengths supplied by SQLite.
        let a = unsafe { copy_bytes(p1, n1) };
        let b = unsafe { copy_bytes(p2, n2) };
        let res = (|| {
            let pair = vec![
                V::str(codec::decode(&a, "utf-8", "strict")?),
                V::str(codec::decode(&b, "utf-8", "strict")?),
            ];
            scope.call("compare", id.addr() as i64, 0, pair)?.as_i64()
        })();
        match res {
            Ok(x) => x.signum() as i32,
            Err(e) => {
                scope.failure = Some(e);
                0
            }
        }
    })
    .unwrap_or(0)
}
unsafe extern "C" fn trace(_: u32, owner: User, stmt: User, _text: User) -> i32 {
    invoke(owner.cast(), |scope| {
        // SAFETY: registered for SQLITE_TRACE_STMT only.
        let (text, fallback) = unsafe {
            let raw = sqlite3_expanded_sql(stmt.cast());
            if raw.is_null() {
                (c_text(sqlite3_sql(stmt.cast())), 1)
            } else {
                let s = c_text(raw);
                sqlite3_free(raw.cast());
                (s, 0)
            }
        };
        let _ = scope.call("trace", 0, fallback, vec![text]);
    });
    0
}
unsafe extern "C" fn progress(owner: User) -> i32 {
    invoke(owner.cast(), |scope| {
        let result = scope
            .call("progress", 0, 0, vec![])
            .and_then(|v| scope.vm.truth(&v));
        i32::from(result.unwrap_or(true))
    })
    .unwrap_or(1)
}
unsafe extern "C" fn authorize(
    owner: User,
    code: i32,
    a: *const c_char,
    b: *const c_char,
    db: *const c_char,
    trigger: *const c_char,
) -> i32 {
    invoke(owner.cast(), |scope| {
        // SAFETY: null arguments are meaningful for some action codes.
        let args = unsafe {
            vec![
                V::int(code.into()),
                c_text(a),
                c_text(b),
                c_text(db),
                c_text(trigger),
            ]
        };
        scope
            .call("authorize", 0, 0, args)
            .and_then(|v| v.as_i64())
            .ok()
            .and_then(|x| i32::try_from(x).ok())
            .unwrap_or(SQLITE_DENY)
    })
    .unwrap_or(SQLITE_DENY)
}
pub(super) fn register(h: *mut sqlite3, op: &str, args: &[V]) -> Sql {
    // SAFETY: pApp is an opaque integer token, never interpreted as a
    // pointer. The other cookies identify the database, with no ownership.
    let rc = unsafe {
        match (op, args) {
            ("function" | "aggregate" | "window", [name, narg, token, pure]) => {
                let name = cstring(name)?;
                let n = integer(narg)?;
                let flags = SQLITE_UTF8
                    | if pure.as_i64()? != 0 {
                        SQLITE_DETERMINISTIC
                    } else {
                        0
                    };
                let key: User = ptr::without_provenance_mut(token.as_i64()? as usize);
                if op == "window" && !key.is_null() {
                    sqlite3_create_window_function(
                        h,
                        name.as_ptr(),
                        n,
                        flags,
                        key,
                        Some(step),
                        Some(finalize),
                        Some(value),
                        Some(inverse),
                        None,
                    )
                } else {
                    let mut scalar_hook = None;
                    let mut agg = None;
                    let mut done = None;
                    if op == "function" {
                        scalar_hook = Some(scalar as unsafe extern "C" fn(_, _, _))
                    } else if !key.is_null() {
                        agg = Some(step as unsafe extern "C" fn(_, _, _));
                        done = Some(finalize as unsafe extern "C" fn(_))
                    }
                    sqlite3_create_function_v2(
                        h,
                        name.as_ptr(),
                        n,
                        flags,
                        key,
                        scalar_hook,
                        agg,
                        done,
                        None,
                    )
                }
            }
            ("collation", [name, token]) => {
                let name = cstring(name)?;
                let key: User = ptr::without_provenance_mut(token.as_i64()? as usize);
                sqlite3_create_collation_v2(
                    h,
                    name.as_ptr(),
                    SQLITE_UTF8,
                    key,
                    if key.is_null() { None } else { Some(compare) },
                    None,
                )
            }
            ("trace", [on]) => sqlite3_trace_v2(
                h,
                SQLITE_TRACE_STMT,
                if on.as_i64()? != 0 { Some(trace) } else { None },
                h.cast(),
            ),
            ("progress", [interval]) => {
                let count = integer(interval)?;
                sqlite3_progress_handler(
                    h,
                    count,
                    if count > 0 { Some(progress) } else { None },
                    h.cast(),
                );
                SQLITE_OK
            }
            ("authorize", [on]) => sqlite3_set_authorizer(
                h,
                if on.as_i64()? != 0 {
                    Some(authorize)
                } else {
                    None
                },
                h.cast(),
            ),
            _ => return Err(problem("invalid callback arguments")),
        }
    };
    status(h, rc)?;
    Ok(V::NONE)
}
