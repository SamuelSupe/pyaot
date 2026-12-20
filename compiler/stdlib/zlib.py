"""DEFLATE compression backed by the statically linked Rust implementation."""
import _zlib
from operator import index as _index

DEFLATED = 8
DEF_BUF_SIZE = 16384
DEF_MEM_LEVEL = 8
MAX_WBITS = 15
Z_DEFAULT_COMPRESSION = -1
Z_NO_COMPRESSION, Z_BEST_SPEED, Z_BEST_COMPRESSION = 0, 1, 9
Z_DEFAULT_STRATEGY, Z_FILTERED, Z_HUFFMAN_ONLY, Z_RLE, Z_FIXED = range(5)
Z_NO_FLUSH, Z_PARTIAL_FLUSH, Z_SYNC_FLUSH, Z_FULL_FLUSH, Z_FINISH, Z_BLOCK, Z_TREES = range(7)
# libz-rs-sys::zlibVersion reports the compatibility ABI and Rust backend.
ZLIB_VERSION = ZLIB_RUNTIME_VERSION = '1.3.0-zlib-rs-0.6.10'


class error(Exception):
    pass


def __getattr__(name):
    if name == "__version__":
        from warnings import _deprecated
        _deprecated(name, remove=(3, 20))
        return "1.0"
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")


def adler32(data, value=1, /):
    return _zlib.adler32(data, _index(value))


def crc32(data, value=0, /):
    return _zlib.crc32(data, _index(value))


def adler32_combine(adler1, adler2, len2, /):
    return _zlib.adler32_combine(_index(adler1), _index(adler2), _index(len2))


def crc32_combine(crc1, crc2, len2, /):
    return _zlib.crc32_combine(_index(crc1), _index(crc2), _index(len2))


class _Stream:
    def _run(self, data, limit, flush):
        if self._stream is None:
            raise error("Error -2: inconsistent stream state")
        try:
            return _zlib.run(self._stream, data, limit, flush)
        except ValueError as ex:
            raise error(str(ex)) from None

    def copy(self, /):
        if self._stream is None:
            raise ValueError("Inconsistent stream state")
        copy = object.__new__(type(self))
        copy.__dict__.update(self.__dict__)
        copy._stream = _zlib.copy(self._stream)
        return copy

    __copy__ = copy

    def __deepcopy__(self, memo, /):
        return self.copy()


class Compress(_Stream):
    def __init__(self, level, method, wbits, mem_level, strategy, zdict):
        self._stream = _zlib.create(1, _index(wbits), _index(level), _index(method),
                                   _index(mem_level), _index(strategy), zdict)

    def compress(self, data, /):
        return self._run(data, -1, Z_NO_FLUSH)[0]

    def flush(self, mode=Z_FINISH, /):
        mode = _index(mode)
        if mode == Z_NO_FLUSH:
            return b''
        out, _, end = self._run(b'', -1, mode)
        if end:
            self._stream = None
        return out


def compressobj(level=Z_DEFAULT_COMPRESSION, method=DEFLATED, wbits=MAX_WBITS,
                memLevel=DEF_MEM_LEVEL, strategy=Z_DEFAULT_STRATEGY, zdict=None):
    return Compress(level, method, wbits, memLevel, strategy, zdict)


def compress(data, /, level=Z_DEFAULT_COMPRESSION, wbits=MAX_WBITS):
    try:
        obj = compressobj(level, wbits=wbits)
    except ValueError:
        raise error('Bad compression level') from None
    return obj.compress(data) + obj.flush()


class Decompress(_Stream):
    def __init__(self, wbits, zdict):
        self._stream = _zlib.create(0, _index(wbits), 0, DEFLATED, 0, 0, zdict)
        self.eof = False
        self.unused_data = self.unconsumed_tail = b''

    def decompress(self, data, /, max_length=0):
        n = _index(max_length)
        if n < 0:
            raise ValueError("max_length must be non-negative")
        if self.eof and self._stream is not None:
            self.unused_data += memoryview(data).tobytes()
            return b''
        out, rest, self.eof = self._run(data, n or -1, Z_SYNC_FLUSH)
        if self.eof:
            # Trailer bytes belong exclusively to unused_data. Returning them
            # as pending input too can make a bounded reader loop at EOF.
            self.unused_data += rest
            self.unconsumed_tail = b''
        else:
            self.unconsumed_tail = rest
        return out

    def flush(self, length=DEF_BUF_SIZE, /):
        if _index(length) <= 0:
            raise ValueError("length must be greater than zero")
        data = b''
        if not self.eof:
            data = self.decompress(self.unconsumed_tail)
        if self.eof:
            self._stream = None
        return data


def decompressobj(wbits=MAX_WBITS, zdict=b''):
    return Decompress(wbits, zdict)


def decompress(data, /, wbits=MAX_WBITS, bufsize=DEF_BUF_SIZE):
    if _index(bufsize) < 0:
        raise ValueError("bufsize must be non-negative")
    try:
        obj = decompressobj(wbits)
    except ValueError:
        raise error("Error -2 while preparing to decompress data: inconsistent stream state") from None
    result = obj.decompress(data)
    if not obj.eof:
        raise error("Error -5 while decompressing data: incomplete or truncated stream")
    return result


class _ZlibDecompressor:
    """Buffer unconsumed compressed input for the compression stream adapters."""
    def __init__(self, wbits=MAX_WBITS, zdict=b''):
        self._obj = decompressobj(wbits, zdict)
        self.needs_input = True
        self.eof = False
        self.unused_data = b''

    def decompress(self, data, /, max_length=-1):
        if self.eof:
            raise EOFError("End of stream already reached")
        n = _index(max_length)
        pending = self._obj.unconsumed_tail + memoryview(data).tobytes()
        if n == 0:
            self._obj.unconsumed_tail = pending
            self.needs_input = False
            return b''
        result = self._obj.decompress(pending, max(0, n))
        self.eof = self._obj.eof
        self.unused_data = self._obj.unused_data
        self.needs_input = not self.eof and not self._obj.unconsumed_tail and len(result) != n
        return result
