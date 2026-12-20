"""Memory-mapped file and anonymous buffers on Linux."""
import _mmap
from _mmap import (
    PAGESIZE, ALLOCATIONGRANULARITY, MAP_SHARED, MAP_PRIVATE, MAP_ANONYMOUS,
    MAP_ANON, MAP_NORESERVE, MAP_POPULATE, PROT_READ, PROT_WRITE, PROT_EXEC,
    MS_SYNC, MS_ASYNC, MS_INVALIDATE, MADV_NORMAL, MADV_RANDOM, MADV_SEQUENTIAL,
    MADV_WILLNEED, MADV_DONTNEED, MADV_DONTFORK, MADV_DOFORK, MADV_DONTDUMP,
    MADV_DODUMP, MADV_HUGEPAGE, MADV_NOHUGEPAGE, MADV_MERGEABLE,
    MADV_UNMERGEABLE, MADV_FREE, MADV_REMOVE, MAP_DENYWRITE, MAP_EXECUTABLE, MAP_STACK,
)
from operator import index as _index
from sys import maxsize as _maxsize

ACCESS_DEFAULT, ACCESS_READ, ACCESS_WRITE, ACCESS_COPY = range(4)
_ACCESS = ('ACCESS_DEFAULT', 'ACCESS_READ', 'ACCESS_WRITE', 'ACCESS_COPY')
error = OSError


def _bytes(value):
    if isinstance(value, bytes):
        return value
    with memoryview(value) as view:
        if not view.c_contiguous:
            raise BufferError('underlying buffer is not C-contiguous')
        return view.tobytes()


class mmap:
    __slots__ = ('_buffer', '_access', '_offset', '_pos', '__weakref__')
    _native_mmap = True

    def __reduce__(self):
        raise TypeError("cannot pickle 'mmap.mmap' object")

    def __new__(cls, fileno, length, flags=MAP_SHARED, prot=PROT_READ | PROT_WRITE,
                access=ACCESS_DEFAULT, offset=0, *, trackfd=True):
        fileno, length = _index(fileno), _index(length)
        flags, prot = _index(flags), _index(prot)
        access, offset = _index(access), _index(offset)
        if access != ACCESS_DEFAULT:
            if flags != MAP_SHARED or prot != (PROT_READ | PROT_WRITE):
                raise ValueError("mmap can't specify both access and flags, prot.")
            if access == ACCESS_READ:
                prot = PROT_READ
            elif access == ACCESS_COPY:
                flags = MAP_PRIVATE
            elif access != ACCESS_WRITE:
                raise ValueError('mmap invalid access parameter.')
        elif not prot & PROT_WRITE:
            access = ACCESS_READ
        self = object.__new__(cls)
        self._buffer = _mmap.create(fileno, length, flags, prot, access, offset, bool(trackfd))
        self._pos, self._offset, self._access = 0, offset, access
        return self

    def __repr__(self):
        if self.closed:
            return '<mmap.mmap closed=True>'
        return (f'<mmap.mmap closed=False, access={_ACCESS[self._access]}, '
                f'length={len(self)}, pos={self._pos}, offset={self._offset}>')

    def __enter__(self):
        self._check()
        return self

    def __exit__(self, *exc):
        self.close()

    def __len__(self):
        return _mmap.length(self._buffer)

    @property
    def closed(self):
        return _mmap.closed(self._buffer)

    def _check(self):
        if self.closed:
            raise ValueError('mmap closed or invalid')

    def close(self, /):
        _mmap.close(self._buffer)

    def size(self, /):
        return _mmap.size(self._buffer)

    def resize(self, newsize, /):
        _mmap.resize(self._buffer, _index(newsize))

    def _position(self, key):
        where = _index(key)
        length = len(self)
        if where < 0:
            where += length
        if not 0 <= where < length:
            raise IndexError('mmap index out of range')
        return where

    def _slice(self, key):
        start, stop, step = key.indices(len(self))
        self._check()
        count = len(range(start, stop, step))
        return (start if count else 0, count, step if count > 1 else 1)

    def __getitem__(self, key):
        if isinstance(key, slice):
            start, count, step = self._slice(key)
            return _mmap.read(self._buffer, start, count, step)
        return _mmap.read(self._buffer, self._position(key), 1, 1)[0]

    def __setitem__(self, key, value):
        if isinstance(key, slice):
            start, count, step = self._slice(key)
            data = _bytes(value)
            self._check()
            if len(data) != count:
                raise IndexError('mmap slice assignment is wrong size')
        else:
            start, step = self._position(key), 1
            value = _index(value)
            self._check()
            if not 0 <= value <= 255:
                raise ValueError('mmap item value must be in range(0, 256)')
            data = bytes((value,))
        # Integer and buffer conversion may re-enter the exporter. The native
        # operation rechecks both endpoints against its current size.
        _mmap.write(self._buffer, start, data, step)

    def __delitem__(self, key):
        self._check()
        raise TypeError("mmap object doesn't support item deletion")

    def __iter__(self):
        pos = 0
        while pos < len(self):
            yield _mmap.read(self._buffer, pos, 1, 1)
            pos += 1

    def seekable(self, /):
        self._check()
        return True

    def seek(self, pos, whence=0, /):
        pos, whence = _index(pos), _index(whence)
        length = len(self)
        if whence == 1:
            pos += self._pos
        elif whence == 2:
            pos += length
        elif whence != 0:
            raise ValueError('unknown seek type')
        if not 0 <= pos <= length:
            raise ValueError('seek out of range')
        self._pos = pos
        return pos

    def tell(self, /):
        self._check()
        return self._pos

    def read(self, n=None, /):
        n = -1 if n is None else _index(n)
        left = max(0, len(self) - self._pos)
        size = left if n < 0 else min(n, left)
        block = _mmap.read(self._buffer, self._pos, size, 1)
        self._pos += size
        return block

    def read_byte(self, /):
        if self._pos >= len(self):
            raise ValueError('read byte out of range')
        byte = self[self._pos]
        self._pos += 1
        return byte

    def readline(self, /):
        newline = self.find(b'\n')
        return self.read(None if newline < 0 else newline + 1 - self._pos)

    def write(self, data, /):
        data = _bytes(data)
        if len(data) > len(self) - self._pos:
            raise ValueError('data out of range')
        _mmap.write(self._buffer, self._pos, data, 1)
        self._pos += len(data)
        return len(data)

    def write_byte(self, byte, /):
        byte = _index(byte)
        if self._pos >= len(self):
            raise ValueError('write byte out of range')
        if not 0 <= byte <= 255:
            raise OverflowError('unsigned byte integer out of range')
        self[self._pos] = byte
        self._pos += 1

    def move(self, dest, src, count, /):
        dest, src, count = _index(dest), _index(src), _index(count)
        length = len(self)
        if min(dest, src, count) < 0 or max(dest, src) + count > length:
            raise ValueError('source, destination, or count out of range')
        _mmap.move(self._buffer, dest, src, count)

    def _find(self, needle, start, end, reverse):
        needle = _bytes(needle)
        start = self._pos if start is None else _index(start)
        end = None if end is None else _index(end)
        length = len(self)
        if start > length:
            return -1
        start, end, _ = slice(start, end).indices(length)
        if len(needle) > end - start:
            return -1
        if not needle:
            return end if reverse else start
        # Keep searches over multi-gigabyte sparse files bounded. Overlap
        # consecutive windows so a match may straddle a window boundary.
        window = max(65536, len(needle) * 2)
        while start < end:
            lo = max(start, end-window) if reverse else start
            hi = end if reverse else min(end, start+window)
            block = _mmap.read(self._buffer, lo, hi-lo, 1)
            pos = block.rfind(needle) if reverse else block.find(needle)
            if pos >= 0:
                return lo + pos
            if lo == start and hi == end:
                break
            if reverse:
                end = lo + len(needle) - 1
            else:
                start = hi - len(needle) + 1
        return -1

    def find(self, view, start=None, end=None, /):
        return self._find(view, start, end, False)

    def rfind(self, view, start=None, end=None, /):
        return self._find(view, start, end, True)

    def flush(self, offset=0, size=-1, /, *, flags=0):
        offset, size, flags = _index(offset), _index(size), _index(flags)
        length = len(self)
        if size == -1:
            size = length - offset
        if offset < 0 or size < 0 or offset + size > length:
            raise ValueError('flush values out of range')
        if self._access not in (ACCESS_READ, ACCESS_COPY):
            _mmap.flush(self._buffer, offset, size, flags or MS_SYNC)

    def madvise(self, option, start=0, length=None, /):
        option, start = _index(option), _index(start)
        length = None if length is None else _index(length)
        size = len(self)
        if not 0 <= start < size:
            raise ValueError('madvise start out of bounds')
        if length is None:
            length = size - start
        if length < 0:
            raise ValueError('madvise length invalid')
        if length > _maxsize - start:
            raise OverflowError('madvise length too large')
        _mmap.advise(self._buffer, start, min(length, size-start), option)

    def set_name(self, name, /):
        _mmap.set_name(self._buffer, name)
