//! File-backed and in-memory storage interfaces. Blob and backup handles
//! outlive individual calls but are always released before their databases.
use super::*;

pub struct Blob {
    owner: Rc<Database>,
    ptr: *mut sqlite3_blob,
}
impl Drop for Blob {
    fn drop(&mut self) {
        // SAFETY: owned by this handle exactly once; SQLite's close_v2
        // retains the zombie database until this last blob goes away.
        unsafe {
            sqlite3_blob_close(self.ptr);
        }
    }
}
fn blob<'a>(db: &Rc<Database>, value: &'a V) -> Sql<&'a Blob> {
    if let Some(Obj::Sql(r)) = value.obj()
        && let Resource::Blob(blob) = &**r
        && Rc::ptr_eq(db, &blob.owner)
    {
        return Ok(blob);
    }
    Err(problem("expected a blob on this database"))
}

pub struct Backup {
    origin: Rc<Database>,
    target: Rc<Database>,
    ptr: *mut sqlite3_backup,
    done: Cell<bool>,
}
impl Backup {
    fn finish(&self) -> i32 {
        if self.done.replace(true) {
            return SQLITE_OK;
        }
        // SAFETY: the destination is reserved for this backup, and both
        // connections remain owned until sqlite3_backup_finish returns.
        let rc = unsafe { sqlite3_backup_finish(self.ptr) };
        self.target.destination.set(false);
        self.origin.active.set(self.origin.active.get() - 1);
        rc
    }
}
impl Drop for Backup {
    fn drop(&mut self) {
        self.finish();
    }
}

pub(super) fn call(db: &Rc<Database>, op: &str, args: &[V]) -> Sql {
    let h = db.live()?;
    match (op, args) {
        ("serialize", [name]) => {
            let name = cstring(name)?;
            let mut len = 0;
            // SAFETY: request an owned SQLite allocation and release it
            // after taking a copy, including when allocation of Vec fails.
            let ptr = unsafe { sqlite3_serialize(h, name.as_ptr(), &mut len, 0) };
            if ptr.is_null() {
                return Err(Issue::Database(
                    -2,
                    format!("unable to serialize '{}'", name.to_string_lossy()),
                ));
            }
            let mut data = Vec::new();
            let allocated = data.try_reserve_exact(len as usize);
            unsafe {
                if allocated.is_ok() {
                    data.extend_from_slice(std::slice::from_raw_parts(ptr, len as usize))
                }
                sqlite3_free(ptr.cast());
            }
            allocated.map_err(|_| err("MemoryError", ""))?;
            Ok(V::bytes(data))
        }
        ("deserialize", [name, source]) => {
            if db.active.get() != 0 {
                return Err(problem("database is busy"));
            }
            let name = cstring(name)?;
            let data = methods::binary::bytes_data(source)?;
            let size = data.len() as i64;
            // SAFETY: SQLite requires memory from its allocator. With
            // FREEONCLOSE it takes ownership even when deserialize fails.
            unsafe {
                let ptr = sqlite3_malloc64((size as u64).max(1)).cast::<u8>();
                if ptr.is_null() {
                    return Err(err("MemoryError", "").into());
                }
                ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
                status(
                    h,
                    sqlite3_deserialize(
                        h,
                        name.as_ptr(),
                        ptr,
                        size,
                        size,
                        SQLITE_DESERIALIZE_FREEONCLOSE | SQLITE_DESERIALIZE_RESIZEABLE,
                    ),
                )?;
            }
            Ok(V::NONE)
        }
        ("blob", [schema, table, column, rowid, readonly]) => {
            let (name, table, column) = (cstring(schema)?, cstring(table)?, cstring(column)?);
            let mut ptr = ptr::null_mut();
            let writable = i32::from(readonly.as_i64()? == 0);
            // SAFETY: names live through the call; the blob is owned on success.
            status(h, unsafe {
                sqlite3_blob_open(
                    h,
                    name.as_ptr(),
                    table.as_ptr(),
                    column.as_ptr(),
                    rowid.as_i64()?,
                    writable,
                    &mut ptr,
                )
            })?;
            let owner = resource(Resource::Blob(Blob {
                owner: db.clone(),
                ptr,
            }));
            Ok(V::tuple(vec![
                owner,
                V::int(unsafe { sqlite3_blob_bytes(ptr) }.into()),
            ]))
        }
        ("read", [value, offset, count]) => {
            let ptr = blob(db, value)?.ptr;
            let offset = integer(offset)?;
            let n = integer(count)?;
            if n < 0 || offset < 0 || n > unsafe { sqlite3_blob_bytes(ptr) } - offset {
                return Err(value_error("offset out of blob range").into());
            }
            let mut data = vec![0u8; n as usize];
            // SAFETY: allocation contains n writable bytes.
            status(h, unsafe {
                sqlite3_blob_read(ptr, data.as_mut_ptr().cast(), n, offset)
            })?;
            Ok(V::bytes(data))
        }
        ("write", [value, offset, data]) => {
            let ptr = blob(db, value)?.ptr;
            let data = methods::binary::bytes_data(data)?;
            let n = super::statement::size(&data)?;
            // SAFETY: data remains valid during the synchronous write.
            status(h, unsafe {
                sqlite3_blob_write(ptr, data.as_ptr().cast(), n, integer(offset)?)
            })?;
            Ok(V::NONE)
        }
        ("backup", [target, name]) => {
            let other = db_arg(target)?;
            if Rc::ptr_eq(db, other) {
                return Err(value_error("target cannot be the same connection instance").into());
            }
            if other.active.get() != 0 {
                return Err(problem("backup destination is busy"));
            }
            let dst = other.live()?;
            let name = cstring(name)?;
            // SAFETY: SQLite borrows both databases until Backup::finish.
            let ptr = unsafe { sqlite3_backup_init(dst, c"main".as_ptr(), h, name.as_ptr()) };
            if ptr.is_null() {
                status(dst, unsafe { sqlite3_errcode(dst) })?;
                return Err(problem("unable to start backup"));
            }
            other.destination.set(true);
            db.active.set(db.active.get() + 1);
            Ok(resource(Resource::Backup(Backup {
                origin: db.clone(),
                target: other.clone(),
                ptr,
                done: Cell::new(false),
            })))
        }
        ("finish_backup", [value]) => {
            let Some(Obj::Sql(r)) = value.obj() else {
                return Err(problem("expected backup"));
            };
            let Resource::Backup(job) = &**r else {
                return Err(problem("expected backup"));
            };
            if !Rc::ptr_eq(db, &job.origin) {
                return Err(problem("invalid backup"));
            }
            job.finish();
            Ok(V::NONE)
        }
        ("copy_pages", [value, pages]) => {
            let Some(Obj::Sql(r)) = value.obj() else {
                return Err(problem("expected backup"));
            };
            let Resource::Backup(job) = &**r else {
                return Err(problem("expected backup"));
            };
            if !Rc::ptr_eq(db, &job.origin) || job.done.get() {
                return Err(problem("invalid backup"));
            }
            let target = job.target.handle.get();
            // SAFETY: job is unfinished and owns both databases.
            let (rc, remaining, total) = unsafe {
                let rc = sqlite3_backup_step(job.ptr, integer(pages)?);
                (
                    rc,
                    sqlite3_backup_remaining(job.ptr),
                    sqlite3_backup_pagecount(job.ptr),
                )
            };
            if rc == SQLITE_DONE {
                status(target, job.finish())?
            } else if !matches!(rc, SQLITE_OK | SQLITE_BUSY | SQLITE_LOCKED) {
                job.finish();
                status(target, rc)?
            }
            Ok(V::tuple(vec![
                V::int(rc.into()),
                V::int(remaining.into()),
                V::int(total.into()),
            ]))
        }
        _ => Err(problem("invalid database operation")),
    }
}
