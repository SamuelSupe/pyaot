"""Common stream state for the statically linked native codecs."""
import _pack
import operator


def _invoke(error, fn, /, *args):
    try:
        return fn(*args)
    except OSError as exc:
        if error is OSError:
            raise
        raise error(*exc.args) from None


class Stream:
    __slots__ = ('_handle',)
    _error = OSError

    def __reduce__(self):
        raise TypeError(f"cannot pickle '{type(self).__name__}' object")

    def __reduce_ex__(self, protocol):
        return self.__reduce__()


class Encoder(Stream):
    __slots__ = ('_finished',)

    def _init(self, handle):
        self._handle = handle
        self._finished = False

    def compress(self, data, /):
        if self._finished:
            raise ValueError('Compressor has been flushed')
        return _invoke(self._error, _pack.run, self._handle, data, -1, 0)[0]

    def flush(self):
        if self._finished:
            raise ValueError('Repeated call to flush()')
        data = _invoke(self._error, _pack.run, self._handle, b'', -1, 2)[0]
        self._finished = True
        return data


class Decoder(Stream):
    __slots__ = ('_eof', '_input', '_unused', '_check')

    def _init(self, handle, check=0):
        self._handle = handle
        self._eof = False
        self._input = True
        self._unused = b''
        self._check = check

    @property
    def eof(self):
        return self._eof

    @property
    def needs_input(self):
        return self._input

    @property
    def unused_data(self):
        return self._unused

    def decompress(self, /, data, max_length=-1):
        if not hasattr(self, '_handle'):
            self.__init__()
        result = _invoke(self._error, _pack.run, self._handle, data, operator.index(max_length), 0)
        data, self._eof, self._input, self._unused, self._check = result
        return data

