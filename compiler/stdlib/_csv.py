"""Stateful CSV records and dialects for the native compiler."""
QUOTE_MINIMAL, QUOTE_ALL, QUOTE_NONNUMERIC, QUOTE_NONE, QUOTE_STRINGS, QUOTE_NOTNULL = range(6)
_dialects = {}
_limit = 131072
_missing = object()


class Error(Exception):
    pass


def field_size_limit(new_limit=_missing, /):
    global _limit
    old = _limit
    if new_limit is not _missing:
        if not isinstance(new_limit, int):
            raise TypeError("limit must be an integer")
        if not -(1 << 63) <= new_limit < (1 << 63):
            raise OverflowError("Python int too large to convert to C ssize_t")
        _limit = new_limit
    return old


def list_dialects():
    return list(_dialects)


def unregister_dialect(name, /):
    if name not in _dialects:
        raise Error("unknown dialect")
    del _dialects[name]


def get_dialect(name, /):
    if name not in _dialects:
        raise Error("unknown dialect")
    return _dialects[name]


def register_dialect(name, /, dialect=None, **options):
    if not isinstance(name, str):
        raise TypeError("dialect name must be a string")
    _dialects[name] = Dialect(dialect, **options)


_defaults = dict(delimiter=',', quotechar='"', doublequote=True, skipinitialspace=False,
                 lineterminator='\r\n', quoting=QUOTE_MINIMAL, escapechar=None, strict=False)


class Dialect:
    __slots__ = tuple(_defaults)

    def __init__(self, dialect=None, **options):
        if isinstance(dialect, str):
            dialect = get_dialect(dialect)
        for key in options:
            if key not in _defaults:
                raise TypeError(f"'{key}' is an invalid keyword argument for this function")
        if 'quotechar' in options and options['quotechar'] is None:
            options.setdefault('quoting', QUOTE_NONE)
        for key, default in _defaults.items():
            value = options[key] if key in options else getattr(dialect, key, default)
            if key in ('doublequote', 'skipinitialspace', 'strict'):
                value = bool(value)
            elif key == 'quoting':
                if type(value) is not int or value not in range(6):
                    raise TypeError('bad "quoting" value')
            elif key == 'lineterminator':
                if not isinstance(value, str):
                    raise TypeError(f'"lineterminator" must be a string, not {type(value).__name__}')
            elif key == 'delimiter' or value is not None:
                if not isinstance(value, str) or len(value) != 1:
                    want = 'a unicode character' if key == 'delimiter' else 'a unicode character or None'
                    actual = f'a string of length {len(value)}' if isinstance(value, str) else type(value).__name__
                    raise TypeError(f'"{key}" must be {want}, not {actual}')
                if value in '\n\r':
                    raise ValueError(f'bad {key} value')
            object.__setattr__(self, key, value)
        if self.quoting != QUOTE_NONE and self.quotechar is None:
            raise TypeError('quotechar must be set if quoting enabled')
        seen = {}
        for key in ('delimiter', 'escapechar', 'quotechar'):
            value = getattr(self, key)
            if value is not None:
                if value == ' ' and key != 'delimiter' and self.skipinitialspace:
                    raise ValueError(f"bad {key} value")
                if value in self.lineterminator:
                    raise ValueError(f"bad {key} or lineterminator value")
                if value in seen:
                    raise ValueError(f"bad {seen[value]} or {key} value")
                seen[value] = key

    def __reduce__(self):
        raise TypeError("cannot pickle '_csv.Dialect' object")

    def __setattr__(self, key, value):
        raise AttributeError('readonly attribute')

    def __delattr__(self, key):
        raise AttributeError('readonly attribute')


def _convert(field, quoted, mode):
    value = ''.join(field)
    if not quoted:
        if value == '' and mode in (QUOTE_NOTNULL, QUOTE_STRINGS):
            return None
        if value and mode in (QUOTE_NONNUMERIC, QUOTE_STRINGS):
            return float(value)
    return value


def _add(field, char):
    if len(field) >= _limit:
        raise Error(f"field larger than field limit ({_limit})")
    field.append(char)


class reader:
    def __init__(self, iterable, /, dialect='excel', **options):
        self.dialect = Dialect(dialect, **options)
        self._lines = iter(iterable)
        self.line_num = 0
        self._reading = False

    def __iter__(self):
        return self

    def __next__(self):
        if self._reading:
            raise Error("reader is already executing")
        self._reading = True
        try:
            return self._record()
        finally:
            self._reading = False

    def _record(self):
        d = self.dialect
        row = []
        field = []
        quoted = inside = escaped = after = started = False
        for line in self._lines:
            self.line_num += 1
            if not isinstance(line, str):
                raise Error("iterator should return strings, not bytes (the file should be opened in text mode)")
            ended = continuation = False
            for c in line:
                if ended:
                    if c not in '\r\n':
                        raise Error("new-line character seen in unquoted field - do you need to open the file with newline=''?")
                    continue
                continuation = False
                if escaped:
                    _add(field, c)
                    escaped = False
                    continuation = not inside and c in '\r\n'
                    continue
                if inside:
                    if c == d.escapechar:
                        escaped = True
                    elif c == d.quotechar:
                        inside = False
                        after = d.doublequote
                    else:
                        _add(field, c)
                    continue
                if after:
                    after = False
                    if c == d.quotechar:
                        inside = True
                        _add(field, c)
                        continue
                    if c != d.delimiter and c not in '\r\n':
                        if d.strict:
                            raise Error(f"'{d.delimiter}' expected after '{d.quotechar}'")
                        _add(field, c)
                        continue
                if c in '\r\n':
                    ended = True
                    continue
                if not started and c == d.quotechar and d.quoting != QUOTE_NONE:
                    quoted = inside = started = True
                elif c == d.escapechar:
                    escaped = started = True
                elif c == ' ' and d.skipinitialspace and not started:
                    continue
                elif c == d.delimiter:
                    row.append(_convert(field, quoted, d.quoting))
                    field = []
                    quoted = started = False
                else:
                    started = True
                    _add(field, c)
            if escaped:
                _add(field, '\n')
                escaped = False
                continuation = True
            if inside or continuation:
                continue
            if started or row or (d.skipinitialspace and line.strip('\n\r')):
                row.append(_convert(field, quoted, d.quoting))
            return row
        if not row and not started:
            raise StopIteration
        if d.strict:
            raise Error("unexpected end of data")
        row.append(_convert(field, quoted, d.quoting))
        return row


def _encode(value, d, single):
    q = d.quoting
    quoted = (q == QUOTE_ALL or
              q == QUOTE_NONNUMERIC and not isinstance(value, (int, float, complex)) or
              q == QUOTE_STRINGS and isinstance(value, str) or
              q == QUOTE_NOTNULL and value is not None)
    text = '' if value is None else str(value)
    if not text and (single or d.delimiter == ' ' and d.skipinitialspace):
        if q == QUOTE_NONE or value is None and q in (QUOTE_STRINGS, QUOTE_NOTNULL):
            raise Error("single empty field record must be quoted")
        quoted = True
    chars = []
    for c in text:
        escape = False
        if c in (d.delimiter, d.escapechar, d.quotechar, '\n', '\r') or c in d.lineterminator:
            if q == QUOTE_NONE or c == d.escapechar:
                escape = True
            elif c == d.quotechar and not d.doublequote:
                escape = True
            else:
                quoted = True
                if c == d.quotechar:
                    chars.append(c)
        if escape:
            if d.escapechar is None:
                raise Error("need to escape, but no escapechar set")
            chars.append(d.escapechar)
        chars.append(c)
    text = ''.join(chars)
    return d.quotechar + text + d.quotechar if quoted else text


class writer:
    def __init__(self, file, /, dialect='excel', **options):
        self._write = getattr(file, 'write', None)
        if not callable(self._write):
            raise TypeError('argument 1 must have a "write" method')
        self.dialect = Dialect(dialect, **options)

    def writerow(self, row, /):
        d = self.dialect
        try:
            it = iter(row)
        except TypeError:
            raise Error(f"iterable expected, not {type(row).__name__}") from None
        values = list(it)
        single = len(values) == 1
        fields = [_encode(v, d, single) for v in values]
        return self._write(d.delimiter.join(fields) + d.lineterminator)

    def writerows(self, rows, /):
        for row in rows:
            self.writerow(row)
