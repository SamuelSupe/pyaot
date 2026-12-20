//! Prepared statements retain their database and never expose column buffers.
use super::*;

pub struct Statement {
    db: Rc<Database>,
    ptr: *mut sqlite3_stmt,
    busy: Cell<bool>,
}
impl Drop for Statement {
    fn drop(&mut self) {
        // SAFETY: this is the sole owner of a successful prepare_v2 result.
        unsafe {
            sqlite3_finalize(self.ptr);
        }
    }
}
pub(super) fn get<'a>(db: &Rc<Database>, value: &'a V) -> Sql<&'a Statement> {
    if let Some(Obj::Sql(r)) = value.obj()
        && let Resource::Statement(stmt) = &**r
        && Rc::ptr_eq(db, &stmt.db)
    {
        if stmt.busy.get() {
            return Err(problem("Recursive use of cursors not allowed."));
        }
        return Ok(stmt);
    }
    Err(problem("expected a statement for this database"))
}
pub(super) fn prepare(db: &Rc<Database>, sql: &V) -> Sql {
    let h = db.live()?;
    let raw = codec::encode(sql.as_str()?, "utf-8", "strict")?;
    // Report the SQL length limit separately from SQLite's value limit.
    // SAFETY: h is live and a negative limit queries without changing it.
    if raw.len() > unsafe { sqlite3_limit(h, SQLITE_LIMIT_SQL_LENGTH, -1) } as usize {
        return Err(Issue::Database(
            SQLITE_TOOBIG,
            "query string is too large".into(),
        ));
    }
    let data = CString::new(raw).map_err(|_| problem("the query contains a null character"))?;
    let mut handle = ptr::null_mut();
    let mut tail = ptr::null();
    // SAFETY: data remains valid while copying the returned tail. The new
    // statement owns its compiled SQL separately from the input.
    unsafe {
        status(
            h,
            sqlite3_prepare_v2(h, data.as_ptr(), -1, &mut handle, &mut tail),
        )?;
        let rest = c_text(tail);
        if handle.is_null() {
            return Ok(V::tuple(vec![
                V::NONE,
                rest,
                V::tuple(vec![]),
                V::tuple(vec![]),
                V::TRUE,
            ]));
        }
        let stmt = resource(Resource::Statement(Statement {
            db: db.clone(),
            ptr: handle,
            busy: Cell::new(false),
        }));
        let parameters = (1..=sqlite3_bind_parameter_count(handle))
            .map(|i| c_text(sqlite3_bind_parameter_name(handle, i)))
            .collect();
        let columns = (0..sqlite3_column_count(handle))
            .map(|i| {
                V::tuple(vec![
                    c_text(sqlite3_column_name(handle, i)),
                    c_text(sqlite3_column_decltype(handle, i)),
                ])
            })
            .collect();
        Ok(V::tuple(vec![
            stmt,
            rest,
            V::tuple(parameters),
            V::tuple(columns),
            V::bool(sqlite3_stmt_readonly(handle) != 0),
        ]))
    }
}
pub(super) fn size(bytes: &[u8]) -> Sql<i32> {
    Ok(i32::try_from(bytes.len()).map_err(|_| overflow("string or blob too big"))?)
}
impl Statement {
    pub(super) fn bind(&self, db: *mut sqlite3, params: &V) -> Sql {
        let Some(Obj::Tuple(values)) = params.obj() else {
            return Err(problem("parameters must be a tuple"));
        };
        // SAFETY: statement is live and idle. TRANSIENT asks the driver to
        // make its own copy before each borrowed temporary is released.
        unsafe {
            if values.len() != sqlite3_bind_parameter_count(self.ptr) as usize {
                return Err(problem("incorrect parameter count"));
            }
            for (idx, v) in values.iter().enumerate() {
                let i = (idx + 1) as i32;
                let v = v.storage();
                let rc = if v.is_none() {
                    sqlite3_bind_null(self.ptr, i)
                } else if v.is_int() {
                    let n = v.integer().and_then(|v| v.to_i64()).ok_or_else(|| {
                        overflow("Python int too large to convert to SQLite INTEGER")
                    })?;
                    sqlite3_bind_int64(self.ptr, i, n)
                } else if v.is_float() {
                    sqlite3_bind_double(self.ptr, i, v.as_f64()?)
                } else if let Some(s) = v.text() {
                    let data = codec::encode(s, "utf-8", "strict")?;
                    sqlite3_bind_text(
                        self.ptr,
                        i,
                        data.as_ptr().cast(),
                        size(&data)?,
                        SQLITE_TRANSIENT(),
                    )
                } else {
                    let data = methods::binary::bytes_data(v)?;
                    sqlite3_bind_blob(
                        self.ptr,
                        i,
                        data.as_ptr().cast(),
                        size(&data)?,
                        SQLITE_TRANSIENT(),
                    )
                };
                status(db, rc)?;
            }
        }
        Ok(V::NONE)
    }
    pub(super) fn reset(&self, db: *mut sqlite3) -> Sql {
        // SAFETY: get() rejects a reset while the statement is stepping.
        unsafe {
            sqlite3_reset(self.ptr);
            status(db, sqlite3_clear_bindings(self.ptr))?;
        }
        Ok(V::NONE)
    }
    pub(super) fn step(&self, db: *mut sqlite3, raw: &V) -> Sql {
        let mask = methods::binary::bytes_data(raw)?;
        let ptr = self.ptr;
        self.busy.set(true);
        // SAFETY: get() checked ownership and rejected recursive use.
        let rc = unsafe { sqlite3_step(ptr) };
        self.busy.set(false);
        if rc == SQLITE_DONE {
            return Ok(V::NONE);
        }
        if rc != SQLITE_ROW {
            status(db, rc)?;
        }
        let mut row = vec![];
        // SAFETY: every pointer below is copied before stepping or invoking
        // any user-defined converter. Distinguish empty blobs from NULL.
        unsafe {
            for i in 0..sqlite3_column_count(ptr) {
                let kind = sqlite3_column_type(ptr, i);
                let raw = mask.get(i as usize).is_some_and(|&b| b != 0);
                row.push(match kind {
                    SQLITE_NULL => V::NONE,
                    SQLITE_INTEGER if !raw => V::int(sqlite3_column_int64(ptr, i)),
                    SQLITE_FLOAT if !raw => V::float(sqlite3_column_double(ptr, i)),
                    _ => {
                        let data = sqlite3_column_blob(ptr, i);
                        let bytes = V::bytes(copy_bytes(data, sqlite3_column_bytes(ptr, i)));
                        if !raw && kind == SQLITE_TEXT {
                            V::tuple(vec![bytes])
                        } else {
                            bytes
                        }
                    }
                })
            }
        }
        Ok(V::tuple(row))
    }
}
