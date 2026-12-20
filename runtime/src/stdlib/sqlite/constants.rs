//! Numeric DB-API constants come from the same headers as the linked SQLite.
use super::*;

pub(super) fn export_all(attrs: &V) {
    let names = V::dict();
    macro_rules! codes{
        ($($name:ident),* $(,)?)=>{$({
            let code=V::int($name.into());
            names.put(stringify!($name),code);
        })*};
    }
    codes!(
        SQLITE_ABORT,
        SQLITE_AUTH,
        SQLITE_BUSY,
        SQLITE_CANTOPEN,
        SQLITE_CONSTRAINT,
        SQLITE_CORRUPT,
        SQLITE_DONE,
        SQLITE_EMPTY,
        SQLITE_ERROR,
        SQLITE_FORMAT,
        SQLITE_FULL,
        SQLITE_INTERNAL,
        SQLITE_INTERRUPT,
        SQLITE_IOERR,
        SQLITE_LOCKED,
        SQLITE_MISMATCH,
        SQLITE_MISUSE,
        SQLITE_NOLFS,
        SQLITE_NOMEM,
        SQLITE_NOTADB,
        SQLITE_NOTFOUND,
        SQLITE_OK,
        SQLITE_PERM,
        SQLITE_PROTOCOL,
        SQLITE_RANGE,
        SQLITE_READONLY,
        SQLITE_ROW,
        SQLITE_SCHEMA,
        SQLITE_TOOBIG,
        SQLITE_NOTICE,
        SQLITE_WARNING,
        SQLITE_ABORT_ROLLBACK,
        SQLITE_BUSY_RECOVERY,
        SQLITE_CANTOPEN_FULLPATH,
        SQLITE_CANTOPEN_ISDIR,
        SQLITE_CANTOPEN_NOTEMPDIR,
        SQLITE_CORRUPT_VTAB,
        SQLITE_IOERR_ACCESS,
        SQLITE_IOERR_BLOCKED,
        SQLITE_IOERR_CHECKRESERVEDLOCK,
        SQLITE_IOERR_CLOSE,
        SQLITE_IOERR_DELETE,
        SQLITE_IOERR_DELETE_NOENT,
        SQLITE_IOERR_DIR_CLOSE,
        SQLITE_IOERR_DIR_FSYNC,
        SQLITE_IOERR_FSTAT,
        SQLITE_IOERR_FSYNC,
        SQLITE_IOERR_LOCK,
        SQLITE_IOERR_NOMEM,
        SQLITE_IOERR_RDLOCK,
        SQLITE_IOERR_READ,
        SQLITE_IOERR_SEEK,
        SQLITE_IOERR_SHMLOCK,
        SQLITE_IOERR_SHMMAP,
        SQLITE_IOERR_SHMOPEN,
        SQLITE_IOERR_SHMSIZE,
        SQLITE_IOERR_SHORT_READ,
        SQLITE_IOERR_TRUNCATE,
        SQLITE_IOERR_UNLOCK,
        SQLITE_IOERR_WRITE,
        SQLITE_LOCKED_SHAREDCACHE,
        SQLITE_READONLY_CANTLOCK,
        SQLITE_READONLY_RECOVERY,
        SQLITE_CONSTRAINT_CHECK,
        SQLITE_CONSTRAINT_COMMITHOOK,
        SQLITE_CONSTRAINT_FOREIGNKEY,
        SQLITE_CONSTRAINT_FUNCTION,
        SQLITE_CONSTRAINT_NOTNULL,
        SQLITE_CONSTRAINT_PRIMARYKEY,
        SQLITE_CONSTRAINT_TRIGGER,
        SQLITE_CONSTRAINT_UNIQUE,
        SQLITE_CONSTRAINT_VTAB,
        SQLITE_READONLY_ROLLBACK,
        SQLITE_IOERR_MMAP,
        SQLITE_NOTICE_RECOVER_ROLLBACK,
        SQLITE_NOTICE_RECOVER_WAL,
        SQLITE_BUSY_SNAPSHOT,
        SQLITE_IOERR_GETTEMPPATH,
        SQLITE_WARNING_AUTOINDEX,
        SQLITE_CANTOPEN_CONVPATH,
        SQLITE_IOERR_CONVPATH,
        SQLITE_CONSTRAINT_ROWID,
        SQLITE_READONLY_DBMOVED,
        SQLITE_AUTH_USER,
        SQLITE_IOERR_VNODE,
        SQLITE_IOERR_AUTH,
        SQLITE_OK_LOAD_PERMANENTLY,
        SQLITE_IOERR_BEGIN_ATOMIC,
        SQLITE_IOERR_COMMIT_ATOMIC,
        SQLITE_IOERR_ROLLBACK_ATOMIC,
        SQLITE_ERROR_MISSING_COLLSEQ,
        SQLITE_ERROR_RETRY,
        SQLITE_READONLY_CANTINIT,
        SQLITE_READONLY_DIRECTORY,
        SQLITE_CORRUPT_SEQUENCE,
        SQLITE_LOCKED_VTAB,
        SQLITE_CANTOPEN_DIRTYWAL,
        SQLITE_ERROR_SNAPSHOT,
        SQLITE_CANTOPEN_SYMLINK,
        SQLITE_CONSTRAINT_PINNED,
        SQLITE_OK_SYMLINK,
        SQLITE_BUSY_TIMEOUT,
        SQLITE_CORRUPT_INDEX,
        SQLITE_IOERR_DATA,
        SQLITE_IOERR_CORRUPTFS
    );
    attrs.put("errors", names);
    let constants = V::dict();
    macro_rules! values{
        ($($name:ident),* $(,)?)=>{$(constants.put(stringify!($name),V::int($name.into()));)*};
    }
    values!(
        SQLITE_DENY,
        SQLITE_IGNORE,
        SQLITE_CREATE_INDEX,
        SQLITE_CREATE_TABLE,
        SQLITE_CREATE_TEMP_INDEX,
        SQLITE_CREATE_TEMP_TABLE,
        SQLITE_CREATE_TEMP_TRIGGER,
        SQLITE_CREATE_TEMP_VIEW,
        SQLITE_CREATE_TRIGGER,
        SQLITE_CREATE_VIEW,
        SQLITE_DELETE,
        SQLITE_DROP_INDEX,
        SQLITE_DROP_TABLE,
        SQLITE_DROP_TEMP_INDEX,
        SQLITE_DROP_TEMP_TABLE,
        SQLITE_DROP_TEMP_TRIGGER,
        SQLITE_DROP_TEMP_VIEW,
        SQLITE_DROP_TRIGGER,
        SQLITE_DROP_VIEW,
        SQLITE_INSERT,
        SQLITE_PRAGMA,
        SQLITE_READ,
        SQLITE_SELECT,
        SQLITE_TRANSACTION,
        SQLITE_UPDATE,
        SQLITE_ATTACH,
        SQLITE_DETACH,
        SQLITE_ALTER_TABLE,
        SQLITE_REINDEX,
        SQLITE_ANALYZE,
        SQLITE_CREATE_VTABLE,
        SQLITE_DROP_VTABLE,
        SQLITE_FUNCTION,
        SQLITE_SAVEPOINT,
        SQLITE_RECURSIVE,
        SQLITE_LIMIT_LENGTH,
        SQLITE_LIMIT_SQL_LENGTH,
        SQLITE_LIMIT_COLUMN,
        SQLITE_LIMIT_EXPR_DEPTH,
        SQLITE_LIMIT_COMPOUND_SELECT,
        SQLITE_LIMIT_VDBE_OP,
        SQLITE_LIMIT_FUNCTION_ARG,
        SQLITE_LIMIT_ATTACHED,
        SQLITE_LIMIT_LIKE_PATTERN_LENGTH,
        SQLITE_LIMIT_VARIABLE_NUMBER,
        SQLITE_LIMIT_TRIGGER_DEPTH,
        SQLITE_LIMIT_WORKER_THREADS,
        SQLITE_DBCONFIG_ENABLE_FKEY,
        SQLITE_DBCONFIG_ENABLE_TRIGGER,
        SQLITE_DBCONFIG_ENABLE_FTS3_TOKENIZER,
        SQLITE_DBCONFIG_ENABLE_LOAD_EXTENSION,
        SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE,
        SQLITE_DBCONFIG_ENABLE_QPSG,
        SQLITE_DBCONFIG_TRIGGER_EQP,
        SQLITE_DBCONFIG_RESET_DATABASE,
        SQLITE_DBCONFIG_DEFENSIVE,
        SQLITE_DBCONFIG_WRITABLE_SCHEMA,
        SQLITE_DBCONFIG_DQS_DDL,
        SQLITE_DBCONFIG_DQS_DML,
        SQLITE_DBCONFIG_LEGACY_ALTER_TABLE,
        SQLITE_DBCONFIG_ENABLE_VIEW,
        SQLITE_DBCONFIG_LEGACY_FILE_FORMAT,
        SQLITE_DBCONFIG_TRUSTED_SCHEMA
    );
    attrs.put("constants", constants);
    attrs.put("version", unsafe { c_text(sqlite3_libversion()) });
    // Preserve SQLite's keyword order. sqlite3_keyword_name returns a span,
    // not a NUL-terminated string. Its storage belongs to the linked library.
    let mut keywords = Vec::new();
    for index in 0..unsafe { sqlite3_keyword_count() } {
        let mut data = ptr::null();
        let mut len = 0;
        // SAFETY: index is in the range reported by this same SQLite library.
        let rc = unsafe { sqlite3_keyword_name(index, &mut data, &mut len) };
        if rc == SQLITE_OK && !data.is_null() && len > 0 {
            let bytes = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len as usize) };
            keywords.push(V::str(String::from_utf8_lossy(bytes)));
        }
    }
    attrs.put("keywords", V::tuple(keywords));
}

pub(super) fn config_valid(n: i32) -> bool {
    matches!(
        n,
        SQLITE_DBCONFIG_ENABLE_FKEY
            | SQLITE_DBCONFIG_ENABLE_TRIGGER
            | SQLITE_DBCONFIG_ENABLE_FTS3_TOKENIZER
            | SQLITE_DBCONFIG_ENABLE_LOAD_EXTENSION
            | SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE
            | SQLITE_DBCONFIG_ENABLE_QPSG
            | SQLITE_DBCONFIG_TRIGGER_EQP
            | SQLITE_DBCONFIG_RESET_DATABASE
            | SQLITE_DBCONFIG_DEFENSIVE
            | SQLITE_DBCONFIG_WRITABLE_SCHEMA
            | SQLITE_DBCONFIG_DQS_DDL
            | SQLITE_DBCONFIG_DQS_DML
            | SQLITE_DBCONFIG_LEGACY_ALTER_TABLE
            | SQLITE_DBCONFIG_ENABLE_VIEW
            | SQLITE_DBCONFIG_LEGACY_FILE_FORMAT
            | SQLITE_DBCONFIG_TRUSTED_SCHEMA
    )
}
