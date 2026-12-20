"""SQLite DB-API. The native component owns database and statement handles."""
import _sqlite_native as _native
import os as _os
import operator as _operator

sqlite_version = _native.version
SQLITE_KEYWORDS = _native.keywords
threadsafety = 3
LEGACY_TRANSACTION_CONTROL = -1
PARSE_DECLTYPES = 1
PARSE_COLNAMES = 2
globals().update(_native.constants)
globals().update(_native.errors)
_error_names = {number: name for name, number in _native.errors.items()}


class Warning(Exception): pass
class Error(Exception): pass
class InterfaceError(Error): pass
class DatabaseError(Error): pass
class InternalError(DatabaseError): pass
class OperationalError(DatabaseError): pass
class ProgrammingError(DatabaseError): pass
class IntegrityError(DatabaseError): pass
class DataError(DatabaseError): pass
class NotSupportedError(DatabaseError): pass
class PrepareProtocol: pass


def _checked(response):
    code, result = response
    if not code:
        return result
    if code == -2:
        raise OperationalError(result)
    if code == -1:
        raise ProgrammingError(result)
    primary = code & 255
    if primary == SQLITE_NOMEM:
        raise MemoryError
    if primary == SQLITE_INTERNAL:
        cls = InternalError
    elif primary in (SQLITE_CONSTRAINT, SQLITE_MISMATCH):
        cls = IntegrityError
    elif primary == SQLITE_TOOBIG:
        cls = DataError
    elif primary in (SQLITE_MISUSE, SQLITE_RANGE):
        cls = InterfaceError
    elif primary in (SQLITE_ERROR, SQLITE_PERM, SQLITE_ABORT, SQLITE_BUSY,
                     SQLITE_LOCKED, SQLITE_READONLY, SQLITE_INTERRUPT, SQLITE_IOERR,
                     SQLITE_FULL, SQLITE_CANTOPEN, SQLITE_PROTOCOL, SQLITE_EMPTY, SQLITE_SCHEMA):
        cls = OperationalError
    else:
        cls = DatabaseError
    ex = cls(result)
    ex.sqlite_errorcode = code
    ex.sqlite_errorname = _error_names.get(code, 'unknown')
    raise ex


def complete_statement(statement):
    return _checked(_native.complete(statement))


adapters = {}
converters = {}
_missing = object()


def register_adapter(type, adapter, /):
    adapters[type, PrepareProtocol] = adapter


def register_converter(typename, converter, /):
    converters[typename.upper()] = converter


def adapt(obj, protocol=PrepareProtocol, alternate=_missing, /):
    func = adapters.get((type(obj), protocol))
    if func is not None:
        return func(obj)
    for value, method, arg in ((protocol, '__adapt__', obj), (obj, '__conform__', protocol)):
        func = getattr(value, method, None)
        if func:
            try:
                result = func(arg)
            except TypeError:
                continue
            if result is not None:
                return result
    if alternate is not _missing:
        return alternate
    raise ProgrammingError("can't adapt")


def _contiguous(value):
    with memoryview(value) as buf:
        if not buf.c_contiguous:
            raise BufferError("underlying buffer is not C-contiguous")
        return buf.tobytes()


def _adapt(value, index):
    value = adapt(value, PrepareProtocol, value)
    if value is None or isinstance(value, (bytes, int, float, str)):
        return value
    try:
        return _contiguous(value)
    except TypeError:
        raise ProgrammingError(f"Error binding parameter {index}: type '{type(value).__name__}' is not supported") from None


def _bind(names, params):
    values = []
    if isinstance(params, dict):
        for index, name in enumerate(names, 1):
            if name is None:
                raise ProgrammingError(f'Binding {index} has no name, but you supplied a dictionary (which has only names).')
            try:
                value = params[name[1:]]
            except KeyError:
                raise ProgrammingError(f'You did not supply a value for binding parameter {name}.') from None
            values.append(_adapt(value, index))
    else:
        if not hasattr(params, '__getitem__'):
            raise ProgrammingError('parameters are of unsupported type')
        count = len(params)
        if count != len(names):
            raise ProgrammingError(f'Incorrect number of bindings supplied. The current statement uses {len(names)}, and there are {count} supplied.')
        for index, name in enumerate(names, 1):
            if name is not None and not name.startswith('?'):
                raise ProgrammingError(f"Binding {index} ('{name}') is a named parameter, but you supplied a sequence which requires nameless (qmark) placeholders.")
            values.append(_adapt(params[index - 1], index))
    return tuple(values)


def _skip_comments(sql):
    while True:
        sql = sql.lstrip(' \t\r\n\f')
        if sql.startswith('--'):
            sql = sql.partition('\n')[2]
        elif sql.startswith('/*'):
            sql = sql.partition('*/')[2]
        else:
            return sql


class Row:
    __slots__ = ('_values', '_description')

    def __init__(self, cursor, data, /):
        if not issubclass(type(cursor), Cursor) or not isinstance(data, tuple):
            raise TypeError('expected a Cursor and a tuple')
        self._description = cursor.description or ()
        self._values = data

    def __iter__(self):
        return iter(self._values)

    def __len__(self):
        return len(self._values)

    def __getitem__(self, key):
        if isinstance(key, str):
            for index, desc in enumerate(self._description):
                if key == desc[0] or (key.isascii() and desc[0].isascii() and key.lower() == desc[0].lower()):
                    return self._values[index]
            raise IndexError(f'No item with key {key!r}')
        if isinstance(key, (int, slice)):
            return self._values[key]
        raise IndexError('Index must be int or string')

    def keys(self):
        return [x[0] for x in self._description]

    def __eq__(self, other):
        if not isinstance(other, Row):
            return NotImplemented
        return self._description == other._description and self._values == other._values

    def __hash__(self):
        return hash(self._description) ^ hash(self._values)


def _autocommit(value):
    if value is not False and value is not True and not (type(value) is int and value == -1):
        raise ValueError("autocommit must be True, False, or sqlite3.LEGACY_TRANSACTION_CONTROL")
    return value


def _level(value):
    if value is None:
        return None
    if not isinstance(value, str):
        raise TypeError("isolation_level must be str or None")
    level = str.upper(value)
    if level not in ('', 'DEFERRED', 'IMMEDIATE', 'EXCLUSIVE'):
        raise ValueError("isolation_level string must be '', 'DEFERRED', 'IMMEDIATE', or 'EXCLUSIVE'")
    return level


_show_callback_errors = False


def enable_callback_tracebacks(enable, /):
    global _show_callback_errors
    _show_callback_errors = bool(enable)


def _report_callback(exc, callback):
    if _show_callback_errors:
        try:
            label = repr(callback)
        except BaseException:
            label = type(callback).__name__
        _native.report(exc, f"Exception ignored on sqlite3 callback {label}")


def _callback_result(value):
    if isinstance(value, int):
        if not -(1 << 63) <= int(value) < (1 << 63):
            raise OverflowError("Python int too large to convert to SQLite INTEGER")
    elif isinstance(value, str):
        str.encode(value, 'utf-8')
    elif value is not None and not isinstance(value, (float, bytes)):
        try:
            return _contiguous(value)
        except TypeError:
            raise ProgrammingError(
                f"User-defined functions cannot return '{type(value).__name__}' values to SQLite"
            ) from None
    return value


class _AggregateError(Exception):
    def __init__(self, method, missing):
        outcome = 'not defined' if missing else 'raised error'
        self._sqlite_message = f"user-defined aggregate's '{method}' method {outcome}"


class _Callbacks:
    def __init__(self):
        self.next_id = 1
        self.names = {}
        self.functions = {}
        self.aggregates = {}
        self.hooks = {}

    def __call__(self, kind, token, group, args):
        # Keep a strong reference to the current callback even if it removes
        # or replaces itself. Reentrant SQL operations get their own arguments.
        if kind in ('progress', 'trace', 'authorize'):
            func = self.hooks[kind]
            try:
                if kind == 'trace' and group:
                    _report_callback(DataError("Expanded SQL string exceeds the maximum string length"), func)
                value = func(*args)
                if kind == 'progress':
                    return bool(value)
                if kind == 'authorize':
                    if not isinstance(value, int):
                        return SQLITE_DENY
                    if not -(1 << 31) <= value < (1 << 31):
                        raise OverflowError("Python int too large to convert to C int")
                return value
            except BaseException as exc:
                _report_callback(exc, func)
                raise
        func = self.functions[token]
        if kind == 'compare':
            return func(*args)
        method = kind
        missing = False
        try:
            if kind == 'call':
                return _callback_result(func(*args))
            key = token, group
            if kind == 'finalize':
                instance = self.aggregates.pop(key, None)
                if instance is None:
                    return None
            else:
                if key not in self.aggregates:
                    method = '__init__'
                    self.aggregates[key] = func()
                instance = self.aggregates[key]
            method = kind
            missing = True
            operation = getattr(instance, method)
            missing = False
            value = operation(*args)
            if kind in ('value', 'finalize'):
                return _callback_result(value)
        except BaseException as exc:
            _report_callback(exc, func)
            if kind == 'call' or isinstance(exc, (MemoryError, OverflowError)):
                raise
            raise _AggregateError(method, missing) from exc


def _positional(count, *, minimum=False, check_open=False):
    """Honor the positional boundaries of DB-API native methods."""
    from functools import wraps
    def decorate(func):
        @wraps(func)
        def call(self, *args, **kwargs):
            if check_open:
                self._check()
            if len(args) < count or (not minimum and len(args) != count):
                how = 'at least' if minimum else 'exactly'
                suffix = '' if count == 1 else 's'
                raise TypeError(f'{func.__name__}() takes {how} {count} positional argument{suffix} ({len(args)} given)')
            return func(self, *args, **kwargs)
        return call
    return decorate


class Statement:
    __slots__ = ('_record',)
    __module__ = 'sqlite3'

    def __new__(cls, *args, **kwargs):
        raise TypeError("cannot create 'sqlite3.Statement' instances")


def _factory_property(name):
    # The DB-API permits assignment but the fields cannot be deleted.
    private = '_' + name

    def get(obj):
        return getattr(obj, private)

    def set(obj, value):
        setattr(obj, private, value)

    return property(get, set)


class Connection:
    row_factory = _factory_property('row_factory')
    text_factory = _factory_property('text_factory')
    _initialized = False

    def __init__(self, database, *, timeout=5.0, detect_types=0, isolation_level='',
                 check_same_thread=True, factory=None, cached_statements=128,
                 uri=False, autocommit=LEGACY_TRANSACTION_CONTROL):
        self._initialized = False
        self._handle = None
        self._mode = _autocommit(autocommit)
        self._isolation = _level(isolation_level)
        self._detect = _operator.index(detect_types)
        self._capacity = max(0, _operator.index(cached_statements))
        self._cache = {}
        self.row_factory = None
        self.text_factory = str
        self._callback = None
        self._closed = False
        self._handle = _checked(_native.open(_os.fsencode(database), int(timeout * 1000), bool(uri)))
        self._initialized = True
        if self._mode is False:
            self._exec('BEGIN')

    def __del__(self):
        if self._initialized and not self._closed:
            import warnings
            try:
                warnings.warn(f'unclosed database in {self!r}', ResourceWarning, source=self)
            finally:
                self.close()

    @_positional(1, check_open=True)
    def __call__(self, sql, /):
        if not isinstance(sql, str):
            raise TypeError('SQL query must be a string')
        record = self._run('prepare', sql)
        if _skip_comments(record[1]):
            raise ProgrammingError('You can only execute one statement at a time.')
        obj = object.__new__(Statement)
        obj._record = record
        return obj

    def _check_initialized(self):
        if not self._initialized:
            raise ProgrammingError('Base Connection.__init__ not called.')

    def _check(self):
        self._check_initialized()
        if self._closed:
            raise ProgrammingError('Cannot operate on a closed database.')

    def _run(self, name, *args):
        self._check()
        return _checked(_native.run(self._handle, name, self._callback, *args))

    def _take(self, sql):
        # Leasing removes the statement from the cache, so another cursor
        # (or a nested callback) can use identical SQL independently.
        item = self._cache.pop(sql, None)
        return item if item is not None else self._run('prepare', sql)

    def _store(self, sql, record):
        if self._closed or record is None:
            return
        self._run('reset', record[0])
        if self._capacity:
            self._cache.pop(sql, None)
            if len(self._cache) >= self._capacity:
                self._cache.pop(next(iter(self._cache)))
            self._cache[sql] = record

    def _exec(self, sql):
        stmt = self._run('prepare', sql)[0]
        self._run('step', stmt, b'')

    def cursor(self, factory=_missing):
        self._check()
        result = (Cursor if factory is _missing else factory)(self)
        if not issubclass(type(result), Cursor):
            raise TypeError('factory must return a cursor')
        if self.row_factory is not None:
            result.row_factory = self.row_factory
        return result

    def execute(self, sql, parameters=(), /):
        return self.cursor().execute(sql, parameters)

    def executemany(self, sql, parameters, /):
        return self.cursor().executemany(sql, parameters)

    def executescript(self, sql_script, /):
        return self.cursor().executescript(sql_script)

    def close(self):
        self._check_initialized()
        if self._closed:
            return
        if self._mode is False and self.in_transaction:
            self._exec('ROLLBACK')
        self._cache.clear()
        self._run('close')
        self._closed = True
        self._callback = None

    def commit(self):
        self._check()
        if self._mode is not True and self.in_transaction:
            self._exec('COMMIT')
            if self._mode is False:
                self._exec('BEGIN')

    def rollback(self):
        self._check()
        if self._mode is not True and self.in_transaction:
            self._exec('ROLLBACK')
            if self._mode is False:
                self._exec('BEGIN')

    def __enter__(self):
        self._check()
        return self

    def __exit__(self, exc_type, exc, tb):
        if exc_type is None:
            try:
                self.commit()
            except BaseException:
                self.rollback()
                raise
        else:
            self.rollback()
        return False

    @property
    def isolation_level(self):
        self._check()
        return self._isolation

    @isolation_level.setter
    def isolation_level(self, value):
        self._check()
        self._isolation = _level(value)
        if value is None:
            self.commit()

    @isolation_level.deleter
    def isolation_level(self):
        raise AttributeError("cannot delete attribute")

    @property
    def autocommit(self):
        self._check()
        return self._mode

    @autocommit.setter
    def autocommit(self, value):
        self._check()
        self._mode = _autocommit(value)
        if value is True and self.in_transaction:
            self._exec('COMMIT')
        elif value is False and not self.in_transaction:
            self._exec('BEGIN')

    @autocommit.deleter
    def autocommit(self):
        raise AttributeError("cannot delete autocommit attribute")

    @property
    def in_transaction(self):
        return self._run('in_transaction')

    @property
    def total_changes(self):
        return self._run('total_changes')

    def iterdump(self, *, filter=None):
        from sqlite3.dump import _iterdump
        self._check()
        return _iterdump(self, filter=filter)

    def getlimit(self, category, /):
        return self._run('limit', _operator.index(category), -1)

    def setlimit(self, category, limit, /):
        return self._run('limit', _operator.index(category), _operator.index(limit))

    def getconfig(self, op, /):
        return self._run('config', _operator.index(op), -1)

    def setconfig(self, op, enable=True, /):
        self._run('config', _operator.index(op), int(bool(enable)))

    def interrupt(self):
        self._run('interrupt')

    def _register(self, kind, name, count, func, pure=False):
        self._check()
        if self._callback is None:
            self._callback = _Callbacks()
        callbacks = self._callback
        token = callbacks.next_id if func is not None else 0
        if kind == 'collation':
            if func is not None and not callable(func):
                raise TypeError('parameter must be callable')
            self._run(kind, name, token)
        else:
            count = _operator.index(count)
            if not -1 <= count <= 127:
                raise ProgrammingError(f"'narg' must be between -1 and 127, not {count}")
            self._run(kind, name, count, token, bool(pure))
        key = name.lower(), count
        previous = callbacks.names.pop(key, None)
        callbacks.functions.pop(previous, None)
        if token:
            callbacks.next_id += 1
            callbacks.names[key] = token
            callbacks.functions[token] = func

    @_positional(3)
    def create_function(self, name, narg, func, /, *, deterministic=False):
        self._register('function', name, narg, func, deterministic)

    @_positional(3)
    def create_aggregate(self, name, n_arg, aggregate_class, /):
        self._register('aggregate', name, n_arg, aggregate_class)

    def create_window_function(self, name, num_params, aggregate_class, /):
        self._register('window', name, num_params, aggregate_class)

    def create_collation(self, name, callback, /):
        self._register('collation', name, None, callback)

    def _set_hook(self, key, callback, value):
        self._check()
        if self._callback is None:
            self._callback = _Callbacks()
        self._run(key, value)
        self._callback.hooks[key] = callback

    @_positional(1)
    def set_trace_callback(self, trace_callback, /):
        self._set_hook('trace', trace_callback, trace_callback is not None)

    @_positional(1, minimum=True)
    def set_progress_handler(self, progress_handler, /, n):
        self._set_hook('progress', progress_handler, _operator.index(n) if progress_handler is not None else 0)

    @_positional(1)
    def set_authorizer(self, authorizer_callback, /):
        self._set_hook('authorize', authorizer_callback, authorizer_callback is not None)

    def serialize(self, *, name='main'):
        return self._run('serialize', name)

    def deserialize(self, data, /, *, name='main'):
        data = _contiguous(data)
        self._cache.clear()
        self._run('deserialize', name, data)

    def blobopen(self, table, column, row, /, *, readonly=False, name='main'):
        handle, length = self._run('blob', name, table, column, _operator.index(row), bool(readonly))
        blob = object.__new__(Blob)
        blob._connection = self
        blob._handle = handle
        blob._length = length
        blob._pos = 0
        return blob

    def backup(self, target, *, pages=-1, progress=None, name='main', sleep=0.250):
        import time
        if not isinstance(target, Connection):
            raise TypeError('target must be a sqlite3.Connection')
        if progress is not None and not callable(progress):
            raise TypeError('progress argument must be a callable')
        target._check()
        pages = _operator.index(pages) or -1
        target._cache.clear()
        job = self._run('backup', target._handle, name)
        try:
            while True:
                code, remaining, total = self._run('copy_pages', job, pages)
                if code in (SQLITE_BUSY, SQLITE_LOCKED):
                    time.sleep(sleep)
                if progress is not None:
                    progress(code, remaining, total)
                if code == SQLITE_DONE:
                    break
        finally:
            self._run('finish_backup', job)


class Blob:
    __iter__ = None

    def __new__(cls, *args, **kw):
        raise TypeError("cannot create 'sqlite3.Blob' instances")

    def __delitem__(self, key):
        raise TypeError("'sqlite3.Blob' object doesn't support item deletion")

    def _check(self):
        self._connection._check()
        if self._handle is None:
            raise ProgrammingError('Cannot operate on a closed blob.')

    def __len__(self):
        self._check()
        return self._length

    def __enter__(self):
        self._check()
        return self

    def __exit__(self, *exc):
        self._check()
        self.close()

    def close(self):
        self._handle = None

    def tell(self):
        self._check()
        return self._pos

    def seek(self, offset, origin=0, /):
        self._check()
        offset = _operator.index(offset)
        if origin == 1:
            offset += self._pos
        elif origin == 2:
            offset += self._length
        elif origin != 0:
            raise ValueError("'origin' should be os.SEEK_SET, os.SEEK_CUR, or os.SEEK_END")
        if not 0 <= offset <= self._length:
            raise ValueError('offset out of blob range')
        self._pos = offset

    def read(self, length=-1, /):
        self._check()
        length = _operator.index(length)
        left = self._length - self._pos
        amount = left if length < 0 else min(length, left)
        data = self._connection._run('read', self._handle, self._pos, amount)
        self._pos += len(data)
        return data

    def write(self, data, /):
        self._check()
        data = _contiguous(data)
        if len(data) > self._length - self._pos:
            raise ValueError('data longer than blob length')
        self._connection._run('write', self._handle, self._pos, data)
        self._pos += len(data)

    def _range(self, key):
        self._check()
        if isinstance(key, slice):
            try:
                start, end, step = key.indices(self._length)
            except TypeError:
                raise TypeError('slice indices must be integers or None or have an __index__ method') from None
            if step < 0:
                if start <= end:
                    return 0, 0, 1
                raise ValueError("Blob doesn't support slices with a negative step")
            return start, max(start, end), step
        try:
            index = _operator.index(key)
        except TypeError:
            raise TypeError('Blob indices must be integers or slices') from None
        if index < 0:
            index += self._length
        if not 0 <= index < self._length:
            raise IndexError('Blob index out of range')
        return index, index + 1, 1

    def __getitem__(self, key):
        start, end, step = self._range(key)
        data = self._connection._run('read', self._handle, start, end - start)
        return data[::step] if isinstance(key, slice) else data[0]

    def __setitem__(self, key, data):
        start, end, step = self._range(key)
        if isinstance(key, slice):
            data = _contiguous(data)
            if len(data) != len(range(start, end, step)):
                raise IndexError('Blob slice assignment is wrong size')
            if step != 1:
                body = bytearray(self[start:end])
                body[::step] = data
                data = body
        else:
            data = bytes([_operator.index(data)])
        self._connection._run('write', self._handle, start, data)


class Cursor:
    connection = property(_operator.attrgetter('_connection'))
    description = property(_operator.attrgetter('_description'))
    rowcount = property(_operator.attrgetter('_rowcount'))
    lastrowid = property(_operator.attrgetter('_lastrowid'))
    row_factory = _factory_property('row_factory')
    _initialized = _locked = False

    def __init__(self, connection):
        if self._locked:
            raise ProgrammingError('Recursive use of cursors not allowed.')
        if not issubclass(type(connection), Connection):
            raise TypeError('expected a Connection')
        connection._check()
        self._connection = connection
        self._initialized = True
        self._owner = None
        self._description = None
        self._rowcount = -1
        self._lastrowid = None
        self.row_factory = None
        self._closed = self._locked = False
        self._record = self._sql = None
        self._stmt = self._row = None
        self._arraysize = 1

    @property
    def arraysize(self):
        return self._arraysize

    @arraysize.setter
    def arraysize(self, value):
        size = _operator.index(value)
        if size < 0:
            raise ValueError('arraysize must be a non-negative value')
        if size > 0xffffffff:
            raise OverflowError("arraysize out of range")
        self._arraysize = size

    @arraysize.deleter
    def arraysize(self):
        raise AttributeError("arraysize cannot be deleted")

    def _check(self):
        if not self._initialized:
            raise ProgrammingError('Base Cursor.__init__ not called.')
        if self._closed:
            raise ProgrammingError('Cannot operate on a closed cursor.')
        if self._locked:
            raise ProgrammingError('Recursive use of cursors not allowed.')
        self._connection._check()

    def _release(self):
        record = self._record
        sql = self._sql
        self._record = self._sql = self._stmt = self._row = None
        owner, self._owner = self._owner, None
        if record is not None and owner[0] is self._connection._handle:
            self._connection._store(sql, record)

    def close(self):
        if not self._initialized:
            raise ProgrammingError('Base Cursor.__init__ not called.')
        if not self._closed:
            self._check()
            self._locked = True
            try:
                self._release()
                self._closed = True
            finally:
                self._locked = False

    def _describe(self, columns):
        flags = self._connection._detect
        desc, conv = [], []
        for label, declared in columns:
            converter = None
            if flags & PARSE_COLNAMES and '[' in label:
                label, _, tag = label.partition('[')
                converter = converters.get(tag.partition(']')[0].upper())
                label = label.removesuffix(' ')
            if flags & PARSE_DECLTYPES and converter is None and declared:
                key = declared.split(' ', 1)[0].split('(', 1)[0].upper()
                converter = converters.get(key)
            desc.append((label,) + (None,) * 6)
            conv.append(converter)
        self._converters = conv
        self._raw = bytes(int(c is not None) for c in conv)
        self._description = tuple(desc) if desc else None

    def _execute(self, sql, parameters, many):
        self._check()
        if not isinstance(sql, str):
            raise TypeError('SQL query must be a string')
        self._locked = True
        db = self._connection
        self._description = None
        self._rowcount = -1
        try:
            self._release()
            record = db._take(sql)
            stmt, rest, names, columns, readonly = record
            if _skip_comments(rest):
                raise ProgrammingError('You can only execute one statement at a time.')
            if stmt is None:
                return self
            if many and readonly:
                raise ProgrammingError('executemany() can only execute DML statements.')
            self._describe(columns)
            dml = _skip_comments(sql).upper().startswith(('INSERT', 'REPLACE', 'UPDATE', 'DELETE'))
            # A reinitialized connection has a different database. The
            # cursor must finish its own statement and never put it in the
            # next database's cache, even if the SQL text is identical.
            self._owner = db._handle, db._callback
            self._record, self._sql = record, sql
            if not readonly and not dml:
                db._cache.clear()
            self._rowcount = 0 if dml else -1
            if dml and db._mode == LEGACY_TRANSACTION_CONTROL and db._isolation is not None and not db.in_transaction:
                db._exec('BEGIN ' + db._isolation)
            self._stmt = stmt
            for params in parameters:
                db._run('bind', stmt, _bind(names, params))
                row = db._run('step', stmt, self._raw)
                if many:
                    while row is not None:
                        row = db._run('step', stmt, self._raw)
                    db._run('reset', stmt)
                self._row = row
                if row is None and dml:
                    self._rowcount += db._run('changes')
            if not many:
                self._lastrowid = db._run('lastrowid')
            if self._row is None:
                self._release()
            return self
        except BaseException:
            self._release()
            self._rowcount = -1
            raise
        finally:
            self._locked = False

    def execute(self, sql, parameters=(), /):
        return self._execute(sql, (parameters,), False)

    def executemany(self, sql, parameters, /):
        return self._execute(sql, iter(parameters), True)

    def executescript(self, sql_script, /):
        self._check()
        if not isinstance(sql_script, str):
            raise TypeError('script argument must be str')
        if '\0' in sql_script:
            raise ValueError('embedded null character')
        self._locked = True
        try:
            db = self._connection
            db._cache.clear()
            if db._mode == LEGACY_TRANSACTION_CONTROL and db.in_transaction:
                db.commit()
            sql = sql_script
            while sql:
                stmt, sql, _, _, _ = db._run('prepare', sql)
                if stmt is None:
                    break
                while db._run('step', stmt, b'') is not None:
                    pass
            return self
        finally:
            self._locked = False

    def _convert(self, row):
        items = []
        for i, value in enumerate(row):
            converter = self._converters[i]
            if value is not None:
                if converter is not None:
                    value = converter(value) if value else None
                elif type(value) is tuple:
                    raw = value[0]
                    factory = self._connection.text_factory
                    if factory is str:
                        try:
                            value = raw.decode('utf-8')
                        except UnicodeDecodeError:
                            name = self._description[i][0]
                            text = raw.decode('utf-8', 'replace')
                            raise OperationalError(f"Could not decode to UTF-8 column '{name}' with text '{text}'") from None
                    else:
                        value = factory(raw)
            items.append(value)
        return tuple(items)

    def __iter__(self):
        return self

    def __next__(self):
        self._check()
        if self._row is None:
            raise StopIteration
        self._locked = True
        try:
            row = self._convert(self._row)
            handle, callback = self._owner
            self._row = _checked(_native.run(handle, 'step', callback, self._stmt, self._raw))
            if self._row is None:
                self._release()
                if self._rowcount >= 0:
                    self._rowcount = self._connection._run('changes')
        finally:
            self._locked = False
        return self.row_factory(self, row) if self.row_factory is not None else row

    def fetchone(self):
        return next(self, None)

    def fetchall(self):
        return list(self)

    def fetchmany(self, size=_missing):
        if size is _missing:
            size = self.arraysize
        size = _operator.index(size)
        if size < 0:
            raise ValueError('size must be a non-negative value')
        if size > 0xffffffff:
            raise OverflowError("size out of range")
        self._check()
        result = []
        if not size:
            return result
        for item in self:
            result.append(item)
            if len(result) == size:
                break
        return result

    def setinputsizes(self, sizes, /):
        pass

    def setoutputsize(self, size, column=None, /):
        pass


for _type in (Error, DatabaseError, DataError, IntegrityError, InterfaceError, InternalError,
              NotSupportedError, OperationalError, ProgrammingError, Warning):
    _type.__module__ = 'sqlite3'
    setattr(Connection, _type.__name__, _type)
for _type in (Row, Cursor, Connection, PrepareProtocol, Blob):
    _type.__module__ = 'sqlite3'


def connect(database, *positional, timeout=5.0, detect_types=0, isolation_level='',
            check_same_thread=True, factory=Connection, cached_statements=128,
            uri=False, autocommit=LEGACY_TRANSACTION_CONTROL):
    if positional:
        raise TypeError(f'connect() takes at most 1 positional arguments ({1 + len(positional)} given)')
    return factory(database, timeout=timeout, detect_types=detect_types,
                   isolation_level=isolation_level, check_same_thread=check_same_thread,
                   cached_statements=cached_statements, uri=uri, autocommit=autocommit)

