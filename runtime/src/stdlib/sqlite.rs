//! Native SQLite handles own their C objects. No callback or Python object
//! is stored inside SQLite. The Python DB-API layer owns adapters and policy.
use super::*;
use libsqlite3_sys::*;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
mod constants;
mod hooks;
mod statement;
mod storage;
use statement::Statement;

unsafe extern "C" {
    // sqlite3-sys leaves this out of its generated bindings. close_v2
    // defers the final close until every remaining statement is finalized.
    fn sqlite3_close_v2(handle: *mut sqlite3) -> i32;
}

pub enum Resource {
    Connection(Rc<Database>),
    Statement(Statement),
    Blob(storage::Blob),
    Backup(storage::Backup),
}
fn resource(r: Resource) -> V {
    V::new(Obj::Sql(Box::new(r)))
}
pub struct Database {
    handle: Cell<*mut sqlite3>,
    active: Cell<usize>,
    destination: Cell<bool>,
}
impl Database {
    fn live(&self) -> Sql<*mut sqlite3> {
        if self.destination.get() {
            return Err(problem("database is the destination of a running backup"));
        }
        let ptr = self.handle.get();
        if ptr.is_null() {
            return Err(problem("Cannot operate on a closed database."));
        }
        Ok(ptr)
    }
    fn close(&self) {
        let ptr = self.handle.replace(ptr::null_mut());
        if !ptr.is_null() {
            // SAFETY: acquired by sqlite3_open_v2. Replacing with null
            // invalidates subsequent operations and prevents double-close.
            unsafe {
                sqlite3_close_v2(ptr);
            }
        }
    }
}
impl Drop for Database {
    fn drop(&mut self) {
        self.close()
    }
}

enum Issue {
    Python(V),
    Database(i32, String),
}
impl From<V> for Issue {
    fn from(value: V) -> Self {
        Self::Python(value)
    }
}
type Sql<T = V> = Result<T, Issue>;
fn problem(message: &str) -> Issue {
    Issue::Database(-1, message.into())
}
fn status(handle: *mut sqlite3, rc: i32) -> Sql<()> {
    if rc == SQLITE_OK {
        return Ok(());
    }
    // SAFETY: handle is null (failed allocation) or a live connection.
    // Copy the error before another call can invalidate its buffer.
    let (code, message) = unsafe {
        let extended = if handle.is_null() {
            rc
        } else {
            sqlite3_extended_errcode(handle)
        };
        let (code, p) = if handle.is_null() || extended & 255 != rc & 255 {
            (rc, sqlite3_errstr(rc))
        } else {
            (extended, sqlite3_errmsg(handle))
        };
        let msg = if p.is_null() {
            String::from("database error")
        } else {
            codec::os_decode(CStr::from_ptr(p).to_bytes())
        };
        (code, msg)
    };
    Err(Issue::Database(code, message))
}
fn integer(x: &V) -> Sql<i32> {
    Ok(i32::try_from(x.as_i64()?)
        .map_err(|_| overflow("Python int too large to convert to C int"))?)
}
fn cstring(v: &V) -> Sql<CString> {
    CString::new(codec::encode(v.as_str()?, "utf-8", "strict")?)
        .map_err(|_| value_error("embedded null character").into())
}
unsafe fn c_text(p: *const c_char) -> V {
    if p.is_null() {
        return V::NONE;
    }
    // SAFETY: called with NUL-terminated SQLite metadata.
    V::str(codec::os_decode(unsafe { CStr::from_ptr(p) }.to_bytes()))
}
unsafe fn copy_bytes(p: *const c_void, n: i32) -> Vec<u8> {
    if p.is_null() || n <= 0 {
        return vec![];
    }
    // SAFETY: count comes from the column or value byte-count API.
    unsafe { std::slice::from_raw_parts(p.cast(), n as usize) }.to_vec()
}

fn open(path: &V, timeout: &V, uri: &V) -> Sql {
    let bytes = methods::binary::bytes_data(path)?;
    let path = CString::new(bytes).map_err(|_| value_error("embedded null byte"))?;
    let flags = SQLITE_OPEN_READWRITE
        | SQLITE_OPEN_CREATE
        | if uri.as_i64()? != 0 {
            SQLITE_OPEN_URI
        } else {
            0
        };
    let mut handle = ptr::null_mut();
    // SAFETY: filename lives for the call and output slot is initialized.
    let result = unsafe { sqlite3_open_v2(path.as_ptr(), &mut handle, flags, ptr::null()) };
    let owner = Rc::new(Database {
        handle: Cell::new(handle),
        active: Cell::new(0),
        destination: Cell::new(false),
    });
    status(handle, result)?;
    // The bundled amalgamation enables foreign keys by default. Match the
    // reference Linux sqlite3 driver while allowing PRAGMA or setconfig.
    let mut setting = 0i32;
    status(handle, unsafe {
        sqlite3_db_config(
            handle,
            SQLITE_DBCONFIG_ENABLE_FKEY,
            0i32,
            &mut setting as *mut i32,
        )
    })?;
    status(handle, unsafe {
        sqlite3_busy_timeout(handle, integer(timeout)?)
    })?;
    Ok(resource(Resource::Connection(owner)))
}

fn db_arg(x: &V) -> Sql<&Rc<Database>> {
    if let Some(Obj::Sql(r)) = x.obj()
        && let Resource::Connection(db) = &**r
    {
        return Ok(db);
    }
    Err(problem("expected a connection handle"))
}

fn run(db: &Rc<Database>, op: &str, args: &[V]) -> Sql {
    if op == "close" {
        if db.active.get() != 0 || db.destination.get() {
            return Err(problem("Cannot close a database during a callback."));
        }
        db.close();
        return Ok(V::NONE);
    }
    let h = db.live()?;
    match (op, args) {
        ("prepare", [sql]) => statement::prepare(db, sql),
        ("bind", [stmt, params]) => statement::get(db, stmt)?.bind(h, params),
        ("step", [stmt, raw]) => statement::get(db, stmt)?.step(h, raw),
        ("reset", [stmt]) => statement::get(db, stmt)?.reset(h),
        ("in_transaction", []) => Ok(V::bool(unsafe { sqlite3_get_autocommit(h) } == 0)),
        ("changes", []) => Ok(V::int(unsafe { sqlite3_changes64(h) })),
        ("total_changes", []) => Ok(V::int(unsafe { sqlite3_total_changes64(h) })),
        ("lastrowid", []) => Ok(V::int(unsafe { sqlite3_last_insert_rowid(h) })),
        ("interrupt", []) => {
            unsafe { sqlite3_interrupt(h) };
            Ok(V::NONE)
        }
        ("limit", [key, value]) => {
            let id = integer(key)?;
            let previous = unsafe { sqlite3_limit(h, id, integer(value)?) };
            if previous < 0 {
                return Err(problem("'category' is out of bounds"));
            }
            Ok(V::int(previous.into()))
        }
        ("config", [key, value]) => {
            let id = integer(key)?;
            if !constants::config_valid(id) {
                return Err(value_error("unknown config").into());
            }
            let mut actual = 0i32;
            // SAFETY: only the int, int* options above are admissible.
            status(h, unsafe {
                sqlite3_db_config(h, id, integer(value)?, &mut actual as *mut i32)
            })?;
            Ok(V::bool(actual != 0))
        }
        (
            "function" | "aggregate" | "window" | "collation" | "trace" | "progress" | "authorize",
            _,
        ) => hooks::register(h, op, args),
        _ => storage::call(db, op, args),
    }
}
pub fn init(attrs: &V) {
    export(attrs, "_sqlite_native", "open run complete report");
    constants::export_all(attrs);
}
pub fn call(vm: &mut Vm, n: &str, args: &[V], kw: &Kw) -> Py {
    no_kw(n, kw)?;
    let result = match (n, args) {
        ("report", [exc, message]) => {
            if !exc.is_err("BaseException") {
                return Err(ty("expected an exception"));
            }
            vm.unraisable(message.as_str()?, exc, &V::NONE);
            return ok();
        }
        ("open", [path, timeout, uri]) => open(path, timeout, uri),
        ("complete", [sql]) => {
            cstring(sql).map(|s| V::bool(unsafe { sqlite3_complete(s.as_ptr()) } != 0))
        }
        ("run", [handle, key, dispatcher, params @ ..]) => {
            db_arg(handle).and_then(|db| hooks::scope(vm, db, dispatcher, key.as_str()?, params))
        }
        _ => return Err(ty("invalid SQLite call")),
    };
    match result {
        Ok(data) => Ok(V::tuple(vec![V::int(0), data])),
        Err(Issue::Python(e)) => Err(e),
        Err(Issue::Database(code, msg)) => Ok(V::tuple(vec![V::int(code.into()), V::str(msg)])),
    }
}
