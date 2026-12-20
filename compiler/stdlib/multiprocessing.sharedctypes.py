#
# Module which supports allocation of ctypes objects from shared memory
#
# multiprocessing/sharedctypes.py
#
# Copyright (c) 2006-2008, R Oudkerk
# Licensed to PSF under a Contributor Agreement.
#

"""Process-shared scalar and array type codes, without loading ctypes."""
from . import get_context
from .context import assert_spawning
from .heap import BufferWrapper
import operator
import struct

__all__ = ['RawValue', 'RawArray', 'Value', 'Array', 'copy', 'synchronized']

_CODES = 'cbBuhHiIlLqQfd'


class _Storage:
    def __init__(self, code, count):
        if not isinstance(code, str) or len(code) != 1 or code not in _CODES:
            raise TypeError('expected a shared scalar typecode from ' + _CODES)
        if count < 0:
            raise ValueError('Array length must be >= 0')
        self.code = code
        self._format = struct.Struct('@' + ('I' if code == 'u' else code))
        self._size = self._format.size
        self._wrapper = BufferWrapper(self._size * count)
        self._bytes = self._wrapper.create_memoryview()
        # Recycled regions of an arena may contain data from a previous value.
        self._bytes[:] = bytes(self._size * count)

    def _load(self, offset):
        value, = self._format.unpack_from(self._bytes, offset * self._size)
        return chr(value) if self.code == 'u' else value

    def _store(self, offset, value):
        if self.code == 'u':
            if not isinstance(value, str) or len(value) != 1:
                raise TypeError('one character unicode string expected')
            value = ord(value)
        elif self.code == 'c':
            if isinstance(value, int):
                value = bytes([value])
            if not isinstance(value, bytes) or len(value) != 1:
                raise TypeError('one character bytes, bytearray or integer expected')
        elif self.code not in 'fd':
            modulus = 1 << (8 * self._size)
            value = operator.index(value) % modulus
            if self.code.islower() and value >= modulus // 2:
                value -= modulus
        self._format.pack_into(self._bytes, offset * self._size, value)

    def __getstate__(self):
        assert_spawning(self)
        return self.code, self._wrapper

    def __setstate__(self, state):
        self.code, self._wrapper = state
        self._format = struct.Struct('@' + ('I' if self.code == 'u' else self.code))
        self._size = self._format.size
        self._bytes = self._wrapper.create_memoryview()

    def __buffer__(self, flags):
        if self.code == 'u':
            return memoryview(self._bytes).cast('I')
        return memoryview(self._bytes).cast(self.code)


class _Scalar(_Storage):
    @property
    def value(self):
        return self._load(0)

    @value.setter
    def value(self, value):
        self._store(0, value)


class _Array(_Storage):
    def __len__(self):
        return len(self._bytes) // self._size

    def _index(self, key):
        index = operator.index(key)
        if index < 0:
            index += len(self)
        if not 0 <= index < len(self):
            raise IndexError('invalid index')
        return index

    def __getitem__(self, key):
        if isinstance(key, slice):
            values = [self._load(i) for i in range(*key.indices(len(self)))]
            if self.code == 'c':
                return b''.join(values)
            if self.code == 'u':
                return ''.join(values)
            return values
        return self._load(self._index(key))

    def __setitem__(self, key, values):
        if isinstance(key, slice):
            indices = range(*key.indices(len(self)))
            if len(values) != len(indices):
                raise ValueError('Can only assign sequence of same size')
            for index, value in zip(indices, values):
                self._store(index, value)
        else:
            self._store(self._index(key), values)


class _String(_Array):
    @property
    def value(self):
        return self[:].split(b'\0' if self.code == 'c' else '\0', 1)[0]

    @value.setter
    def value(self, value):
        expected = bytes if self.code == 'c' else str
        if not isinstance(value, expected):
            raise TypeError('expected ' + expected.__name__)
        if len(value) > len(self):
            raise ValueError('string too long')
        self[:len(value)] = value
        if len(value) < len(self):
            self[len(value)] = b'\0' if self.code == 'c' else '\0'


class _Bytes(_String):
    @property
    def raw(self):
        return self[:]

    @raw.setter
    def raw(self, data):
        data = memoryview(data).tobytes()
        if len(data) > len(self):
            raise ValueError('byte string too long')
        self[:len(data)] = data


def RawValue(typecode_or_type, *args):
    if len(args) > 1:
        raise TypeError('expected at most 1 initializer')
    value = _Scalar(typecode_or_type, 1)
    if args:
        value.value = args[0]
    return value


def RawArray(typecode_or_type, size_or_initializer):
    size = isinstance(size_or_initializer, int)
    count = size_or_initializer if size else len(size_or_initializer)
    cls = _Bytes if typecode_or_type == 'c' else _String if typecode_or_type == 'u' else _Array
    result = cls(typecode_or_type, count)
    if not size:
        result[:] = size_or_initializer
    return result


def Value(typecode_or_type, *args, lock=True, ctx=None):
    '''
    Return a synchronization wrapper for a Value
    '''
    obj = RawValue(typecode_or_type, *args)
    if lock is False:
        return obj
    if lock in (True, None):
        ctx = ctx or get_context()
        lock = ctx.RLock()
    if not hasattr(lock, 'acquire'):
        raise AttributeError("%r has no method 'acquire'" % lock)
    return synchronized(obj, lock, ctx=ctx)

def Array(typecode_or_type, size_or_initializer, *, lock=True, ctx=None):
    '''
    Return a synchronization wrapper for a RawArray
    '''
    obj = RawArray(typecode_or_type, size_or_initializer)
    if lock is False:
        return obj
    if lock in (True, None):
        ctx = ctx or get_context()
        lock = ctx.RLock()
    if not hasattr(lock, 'acquire'):
        raise AttributeError("%r has no method 'acquire'" % lock)
    return synchronized(obj, lock, ctx=ctx)

def copy(obj):
    if isinstance(obj, _Scalar):
        return RawValue(obj.code, obj.value)
    if isinstance(obj, _Array):
        return RawArray(obj.code, obj[:])
    raise TypeError('expected a shared scalar or array')


def synchronized(obj, lock=None, ctx=None):
    if isinstance(obj, SynchronizedBase):
        raise AssertionError('object already synchronized')
    if isinstance(obj, _Scalar):
        return Synchronized(obj, lock, ctx)
    if isinstance(obj, _Bytes):
        return SynchronizedString(obj, lock, ctx)
    if isinstance(obj, _Array):
        return SynchronizedArray(obj, lock, ctx)
    raise TypeError('expected a shared scalar or array')


def make_property(name):
    def get(self):
        with self:
            return getattr(self._obj, name)

    def set(self, value):
        with self:
            setattr(self._obj, name, value)

    return property(get, set)


class SynchronizedBase(object):

    def __init__(self, obj, lock=None, ctx=None):
        self._obj = obj
        if lock:
            self._lock = lock
        else:
            ctx = ctx or get_context()
            self._lock = ctx.RLock()
        self.acquire = self._lock.acquire
        self.release = self._lock.release

    def __enter__(self):
        return self._lock.__enter__()

    def __exit__(self, *args):
        return self._lock.__exit__(*args)

    def __reduce__(self):
        assert_spawning(self)
        return synchronized, (self._obj, self._lock)

    def get_obj(self):
        return self._obj

    def get_lock(self):
        return self._lock

    def __repr__(self):
        return '<%s wrapper for %s>' % (type(self).__name__, self._obj)


class Synchronized(SynchronizedBase):
    value = make_property('value')


class SynchronizedArray(SynchronizedBase):

    def __len__(self):
        return len(self._obj)

    def __getitem__(self, i):
        with self:
            return self._obj[i]

    def __setitem__(self, i, value):
        with self:
            self._obj[i] = value

    def __getslice__(self, start, stop):
        with self:
            return self._obj[start:stop]

    def __setslice__(self, start, stop, values):
        with self:
            self._obj[start:stop] = values


class SynchronizedString(SynchronizedArray):
    value = make_property('value')
    raw = make_property('raw')
