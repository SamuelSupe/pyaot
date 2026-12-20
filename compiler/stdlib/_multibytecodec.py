"""State and stream interfaces for the native multibyte transducers."""
import _native_io as _io
import _codecs


def _getcodec(name, group):
    if not isinstance(name, str):
        raise TypeError('codec name must be str')
    if name not in group:
        raise LookupError('no such codec is supported.')
    return MultibyteCodec(name)


def _initial(name, decoding):
    if name.startswith('iso2022_'):
        return 0x424242 if decoding else 0x4242
    return 0


def _convert(name, data, errors, final, state, decoding):
    if errors not in _codecs._custom:
        return _io._multibyte(name, data, errors, final, state, decoding)
    # Re-run the valid prefix in the original shift state. Exceptions use
    # offsets in the entire input, and handlers can move the cursor backwards.
    offset = 0
    pieces = []
    while True:
        try:
            value, n, flags = _io._multibyte(name, data[offset:], 'strict', final, state, decoding)
        except (UnicodeEncodeError, UnicodeDecodeError) as exc:
            left = offset + exc.start
            exc = type(exc)(exc.encoding, data, left, offset + exc.end, exc.reason)
            replacement, pos = _codecs.lookup_error(errors)(exc)
            if not isinstance(pos, int):
                raise TypeError('position from error handler must be an integer')
            if pos < 0:
                pos += len(data)
            if pos < 0 or pos > len(data):
                raise IndexError('position from error handler out of bounds')
            value, _, state = _io._multibyte(name, data[offset:left], 'strict', False, state, decoding)
            pieces.append(value)
            if not decoding and isinstance(replacement, str):
                replacement, _, state = _io._multibyte(name, replacement, 'strict', False, state, False)
            if not isinstance(replacement, str if decoding else bytes):
                raise TypeError('invalid codec error handler result')
            pieces.append(replacement)
            offset = pos
        else:
            pieces.append(value)
            return ('' if decoding else b'').join(pieces), offset + n, flags


class MultibyteCodec:
    def __init__(self, name):
        self.name = name

    def encode(self, input, errors='strict'):
        output, n, _ = _convert(self.name, input, errors, True, _initial(self.name, False), False)
        return output, n

    def decode(self, input, errors='strict'):
        data = input if isinstance(input, bytes) else memoryview(input).tobytes()
        output, n, _ = _convert(self.name, data, errors, True, _initial(self.name, True), True)
        return output, n


class _Session:
    def __init__(self, errors='strict'):
        self._name = self.codec.name
        self.errors = errors
        self.reset()

    @property
    def errors(self):
        return self._errors

    @errors.setter
    def errors(self, value):
        if not isinstance(value, str):
            raise TypeError('errors must be a string')
        self._errors = value

    def reset(self):
        self._pending = b'' if self._decode else ''
        self._flags = _initial(self._name, self._decode)

    def _feed(self, data, final):
        data = self._pending + data
        value, used, flags = _convert(self._name, data, self._errors, final, self._flags, self._decode)
        # Commit both cursor and shift state only after a successful conversion.
        self._pending, self._flags = data[used:], flags
        return value


class MultibyteIncrementalEncoder(_Session):
    _decode = False

    def encode(self, input, final=False):
        return self._feed(input, final)

    def getstate(self):
        pending = self._pending.encode()
        raw = bytes([len(pending)]) + pending + self._flags.to_bytes(8, 'little')
        return int.from_bytes(raw, 'little')

    def setstate(self, state):
        if not isinstance(state, int):
            raise TypeError('state must be an integer')
        raw = state.to_bytes(17, 'little')
        size = raw[0]
        if size > 8:
            raise UnicodeError('pending buffer too large')
        self._pending = raw[1:1+size].decode()
        self._flags = int.from_bytes(raw[1+size:9+size], 'little')


class MultibyteIncrementalDecoder(_Session):
    _decode = True

    def decode(self, input, final=False):
        return self._feed(input if isinstance(input, bytes) else memoryview(input).tobytes(), final)

    def getstate(self):
        return self._pending, self._flags

    def setstate(self, state):
        if not isinstance(state, tuple) or len(state) != 2:
            raise TypeError('state must be a 2-tuple')
        pending, flags = state
        if not isinstance(pending, bytes) or not isinstance(flags, int):
            raise TypeError('state must be (bytes, int)')
        if len(pending) > 16:
            raise UnicodeDecodeError(self._name, pending, 0, len(pending), 'pending buffer too large')
        if not 0 <= flags < 2 ** 64:
            raise OverflowError('state is out of range')
        self._pending, self._flags = pending, flags


class MultibyteStreamReader(_Session):
    _decode = True

    def __init__(self, stream, errors='strict'):
        self.stream = stream
        _Session.__init__(self, errors)

    def _read(self, func, sizehint, one_line):
        if sizehint == 0:
            return ''
        full = sizehint is None or sizehint < 0
        while True:
            data = func() if full else func(sizehint)
            if not isinstance(data, bytes):
                raise TypeError('stream function returned a non-bytes object')
            result = self._feed(data, not data or (full and not one_line))
            if result or not data or (full and not one_line):
                return result
            sizehint = 1
            full = False

    def read(self, sizehint=-1):
        return self._read(self.stream.read, sizehint, False)

    def readline(self, sizehint=-1):
        return self._read(self.stream.readline, sizehint, True)

    def readlines(self, sizehint=-1):
        return self.read(sizehint).splitlines(True)

    def __iter__(self):
        return self

    def __next__(self):
        data = self.readline()
        if not data:
            raise StopIteration
        return data


class MultibyteStreamWriter(_Session):
    _decode = False

    def __init__(self, stream, errors='strict'):
        self.stream = stream
        self._pending = ''
        self._flags = _initial(self.codec.name, False)
        _Session.__init__(self, errors)

    def write(self, data):
        chunk = self._feed(data, False)
        if chunk:
            self.stream.write(chunk)

    def writelines(self, lines):
        for line in lines:
            self.write(line)

    def reset(self):
        chunk = self._feed('', True)
        if chunk:
            self.stream.write(chunk)
        _Session.reset(self)
