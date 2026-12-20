"""Native file objects and composable byte and text streams."""
from _io import (BytesIO, StringIO, UnsupportedOperation, SEEK_SET, SEEK_CUR, SEEK_END,
                 DEFAULT_BUFFER_SIZE)
import _native_io as _io
import _pyio
import sys
from operator import index as _index
from _pyio import (IOBase, RawIOBase, BufferedIOBase, TextIOBase,
                   BufferedReader, BufferedWriter, BufferedRandom, BufferedRWPair,
                   TextIOWrapper, IncrementalNewlineDecoder, text_encoding)
from abc import ABC, abstractmethod
from _types import GenericAlias as _GenericAlias

__all__ = ["BlockingIOError", "UnsupportedOperation", "DEFAULT_BUFFER_SIZE", "SEEK_SET",
           "SEEK_CUR", "SEEK_END", "open", "open_code", "IOBase", "RawIOBase",
           "FileIO", "BytesIO", "StringIO", "BufferedIOBase", "BufferedReader",
           "BufferedWriter", "BufferedRWPair", "BufferedRandom", "TextIOBase",
           "TextIOWrapper", "IncrementalNewlineDecoder", "text_encoding", "Reader", "Writer"]
BlockingIOError = BlockingIOError

# These common interfaces are shared by the native and layered streams.
for _interface in (IOBase, RawIOBase, BufferedIOBase, TextIOBase, BufferedRWPair,
                   IncrementalNewlineDecoder, text_encoding):
    _interface.__module__ = __name__


class FileIO(_pyio.FileIO):
    __module__ = '_io'
    _finalizing_flag = False

    @property
    def _finalizing(self):
        return self._finalizing_flag

    @_finalizing.setter
    def _finalizing(self, value):
        if type(value) is not bool:
            raise TypeError("attribute value type must be bool")
        self._finalizing_flag = value

    @_finalizing.deleter
    def _finalizing(self):
        raise TypeError("can't delete numeric/char attribute")


class _Buffered:
    _usable = False

    def _initialize(self, raw, buffer_size):
        self._usable = False
        size = _index(buffer_size)
        if size <= 0:
            raise ValueError("buffer size must be strictly positive")
        if size > sys.maxsize:
            raise OverflowError("buffer size is too large")
        super().__init__(raw, size)
        self._usable = True

    @property
    def raw(self):
        if not self._usable:
            raise ValueError("I/O operation on uninitialized object")
        return self._raw

    def detach(self):
        for lock in (getattr(self, '_read_lock', None), getattr(self, '_write_lock', None)):
            if lock is not None and lock.locked():
                raise RuntimeError("reentrant call to a buffered stream")
        return super().detach()


class _BufferedRead(_Buffered):
    def _raw_readinto(self, buf):
        result = self.raw.readinto(buf)
        if result is None:
            return None
        try:
            n = _index(result)
        except TypeError as exc:
            raise OSError("raw readinto() returned an invalid length") from exc
        if n < 0 or n > len(buf):
            raise OSError("raw readinto() returned an invalid length")
        return n

    def _raw_read(self, size):
        if size > sys.maxsize // 2:
            raise MemoryError
        dest = bytearray(size)
        n = self._raw_readinto(dest)
        if n is not None:
            return bytes(dest[:n])

    def read1(self, size=-1, /):
        size = _index(size)
        if size > sys.maxsize:
            raise OverflowError("read size is too large")
        if size > sys.maxsize // 2:
            raise MemoryError
        return super().read1(size)


class BufferedReader(_BufferedRead, _pyio.BufferedReader):
    def __init__(self, raw, buffer_size=DEFAULT_BUFFER_SIZE):
        self._initialize(raw, buffer_size)


class _BufferedWrite(_Buffered):
    def write(self, data, /):
        # bytearray.extend also accepts sequences of integers. Acquire a
        # contiguous byte view before the stream can flush existing data.
        with memoryview(data) as view:
            if not view.c_contiguous:
                raise BufferError('memoryview: underlying buffer is not C-contiguous')
            with view.cast('B') as raw:
                return super().write(raw)


class BufferedWriter(_BufferedWrite, _pyio.BufferedWriter):
    def __init__(self, raw, buffer_size=DEFAULT_BUFFER_SIZE):
        self._initialize(raw, buffer_size)


class BufferedRandom(_BufferedRead, _BufferedWrite, _pyio.BufferedRandom):
    def __init__(self, raw, buffer_size=DEFAULT_BUFFER_SIZE):
        self._initialize(raw, buffer_size)


class TextIOWrapper(_pyio.TextIOWrapper):
    _chunk_size = 8192

    @property
    def _CHUNK_SIZE(self):
        return self._chunk_size

    @_CHUNK_SIZE.setter
    def _CHUNK_SIZE(self, value):
        n = _index(value)
        if n <= 0 or n > sys.maxsize:
            raise ValueError("a strictly positive integer is required")
        self._chunk_size = n

    @_CHUNK_SIZE.deleter
    def _CHUNK_SIZE(self):
        raise AttributeError("_CHUNK_SIZE cannot be deleted")

    @staticmethod
    def _validate_names(encoding, errors):
        for spec in (encoding, errors):
            if spec is not None:
                if not isinstance(spec, str):
                    raise TypeError("encoding and errors must be strings")
                spec.encode("utf-8")
                if '\0' in spec:
                    raise ValueError("embedded null character")

    def __init__(self, buffer, encoding=None, errors=None, newline=None,
                 line_buffering=False, write_through=False):
        self._buffer = None
        self._pending = bytearray()
        self._validate_names(encoding, errors)
        super().__init__(buffer, encoding, errors, newline, line_buffering, write_through)

    def reconfigure(self, *, encoding=None, errors=None, newline=Ellipsis,
                    line_buffering=None, write_through=None):
        if isinstance(encoding, str) and '\0' in encoding:
            raise LookupError("unknown encoding")
        self._validate_names(encoding, errors)
        def flag(value):
            if value is None:
                return None
            n = _index(value)
            if n < -2147483648 or n > 2147483647:
                raise OverflowError("Python int too large to convert to C int")
            return bool(n)
        line_buffering = flag(line_buffering)
        write_through = flag(write_through)
        super().reconfigure(encoding=encoding, errors=errors, newline=newline,
                            line_buffering=line_buffering, write_through=write_through)

    def _drain(self):
        # A write callback may enqueue more bytes or detach the stream.
        while self._pending:
            data, self._pending = bytes(self._pending), bytearray()
            self._attached.write(data)

    def write(self, text):
        self._checkWritable()
        return super().write(text)

    def _write_encoded(self, data):
        if len(self._pending) + len(data) > self._chunk_size:
            self._drain()
        self._pending.extend(data)
        if self._write_through or len(self._pending) >= self._chunk_size:
            self._drain()

    def flush(self):
        self._drain()
        super().flush()
        if self.buffer is None:
            raise ValueError("underlying buffer has been detached")

    def close(self):
        if self.buffer is None or self.closed:
            return
        # A custom buffer's closed property may have called detach().
        if self.buffer is not None:
            super().close()

    def read(self, size=None):
        self._drain()
        return super().read(size)

    def readline(self, size=-1):
        self._drain()
        return super().readline(size)


TextIOBase.register(StringIO)
BufferedIOBase.register(BytesIO)
FileIO.register(_io.FileIO)
for _cls in (TextIOWrapper, BufferedReader, BufferedRandom, BufferedWriter):
    _cls.register(getattr(_io, _cls.__name__))
    _cls.__module__ = '_io'


@staticmethod
def open(file, mode="r", buffering=-1, encoding=None, errors=None, newline=None,
         closefd=True, opener=None):
    return _pyio._open(file, mode, buffering, encoding, errors, newline, closefd, opener,
                       sys.modules[__name__])


@staticmethod
def open_code(path):
    if not isinstance(path, str):
        raise TypeError("open_code requires a str path")
    return open(path, 'rb')


_pyio.__all__ = __all__


class Reader(ABC):
    __class_getitem__ = classmethod(_GenericAlias)

    @abstractmethod
    def read(self, size=..., /):
        pass

    @classmethod
    def __subclasshook__(cls, source):
        if cls is Reader and hasattr(source, 'read'):
            return True
        return NotImplemented


class Writer(ABC):
    __class_getitem__ = classmethod(_GenericAlias)

    @abstractmethod
    def write(self, data, /):
        pass

    @classmethod
    def __subclasshook__(cls, source):
        if cls is Writer and hasattr(source, 'write'):
            return True
        return NotImplemented


_pyio.Reader = Reader
_pyio.Writer = Writer
