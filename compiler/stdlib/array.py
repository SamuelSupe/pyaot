"""Fixed-width arrays backed by the same byte storage exported to memoryview."""
from _array import pack as _pack, unpack as _unpack, address as _address
from operator import index as _index

_sizes = {"b": 1, "B": 1, "u": 4, "w": 4, "h": 2, "H": 2, "i": 4, "I": 4,
          "l": 8, "L": 8, "q": 8, "Q": 8, "e": 2, "f": 4, "d": 8, "Zf": 8, "Zd": 16}
typecodes = tuple(_sizes)


class _ArrayIterator:
    __slots__ = ('_array','_offset')

    def __init__(self, owner):
        self._array = owner
        self._offset = 0

    def __iter__(self):
        return self

    def __next__(self):
        if self._array is None or self._offset >= len(self._array):
            self._array = None
            raise StopIteration
        result = array.__getitem__(self._array, self._offset)
        self._offset += 1
        return result

    def __reduce__(self):
        if self._array is None:
            return iter, ((),)
        return iter, (self._array,), self._offset

    def __setstate__(self, state, /):
        state = _index(state)
        if self._array is not None:
            self._offset = max(0,state)


from _types import GenericAlias as _GenericAlias


class array:
    __class_getitem__ = classmethod(_GenericAlias)
    __slots__ = ('_buffer','_code','__weakref__')
    _native_array = True

    def __new__(cls, typecode, initializer=(), /, **kwargs):
        if kwargs and cls.__init__ is array.__init__:
            raise TypeError('array() takes no keyword arguments')
        if not isinstance(typecode, str):
            raise TypeError("typecode must be a string")
        if typecode not in _sizes:
            raise ValueError("bad typecode")
        if typecode == 'u':
            import warnings
            warnings.warn("The 'u' type code is deprecated and will be removed in Python 3.16",
                          DeprecationWarning, stacklevel=2)
        if isinstance(initializer, str) and typecode not in ('u','w'):
            raise TypeError("cannot use a str to initialize non-Unicode array")
        self = object.__new__(cls)
        self._code = typecode
        self._buffer = bytearray()
        if isinstance(initializer, (bytes, bytearray)):
            self.frombytes(initializer)
        elif isinstance(initializer, array) and self.typecode != initializer.typecode:
            if initializer.typecode in ('u','w') and typecode not in ('u','w'):
                raise TypeError("cannot use a unicode array to initialize non-Unicode array")
            self.extend(iter(initializer))
        else:
            self.extend(initializer)
        return self

    def __init__(self, *args, **kwargs):
        pass

    @property
    def typecode(self):
        return self._code

    @property
    def itemsize(self):
        return _sizes[self._code]

    def __len__(self):
        return len(self._buffer) // self.itemsize

    def __iter__(self):
        return _ArrayIterator(self)

    def buffer_info(self):
        return _address(self._buffer), len(self)

    def _start(self, index):
        i = _index(index)
        if i < 0:
            i += len(self)
        if not 0 <= i < len(self):
            raise IndexError("array index out of range")
        return self.itemsize * i

    def __getitem__(self, index):
        if isinstance(index, slice):
            return array(self._code, self.tolist()[index])
        lo = self._start(index)
        return _unpack(self._code, self._buffer[lo:lo + self.itemsize])[0]

    def __setitem__(self, index, value):
        if isinstance(index, slice):
            if not isinstance(value, array) or self.typecode != value.typecode:
                raise TypeError("can only assign array of same kind to array slice")
            items = self.tolist()
            items[index] = value.tolist()
            self._buffer[:] = _pack(self._code, items)
        else:
            data = _pack(self._code, [value])
            lo = self._start(index)
            self._buffer[lo:lo + self.itemsize] = data

    def __delitem__(self, index):
        if isinstance(index, slice):
            items = self.tolist()
            del items[index]
            self._buffer[:] = _pack(self._code, items)
        else:
            lo = self._start(index)
            del self._buffer[lo:lo + self.itemsize]

    def __eq__(self, other):
        if isinstance(other, array):
            return self.tolist() == other.tolist()
        return NotImplemented

    def __lt__(self, other):
        if isinstance(other, array):
            return self.tolist() < other.tolist()
        return NotImplemented

    def __le__(self, other):
        if isinstance(other, array):
            return self.tolist() <= other.tolist()
        return NotImplemented

    def __add__(self, other):
        if not isinstance(other, array) or self.typecode != other.typecode:
            raise TypeError("can only concatenate arrays of same kind")
        return array(self._code, self._buffer + other._buffer)

    def __iadd__(self, other):
        if not isinstance(other, array):
            raise TypeError("can only append an array")
        self.extend(other)
        return self

    def _factor(self, n):
        from sys import maxsize
        n = _index(n)
        if n > maxsize or n < -maxsize-1:
            raise OverflowError("cannot fit int into an index-sized integer")
        if self._buffer and n > maxsize // len(self._buffer):
            raise MemoryError
        return n

    def __mul__(self, n):
        return array(self._code, self._buffer * self._factor(n))

    __rmul__ = __mul__

    def __imul__(self, n):
        self._buffer *= self._factor(n)
        return self

    def append(self, value):
        self._buffer.extend(_pack(self._code, [value]))

    def extend(self, iterable):
        if isinstance(iterable, array):
            if iterable.typecode != self.typecode:
                raise TypeError("can only extend with array of same kind")
            self._buffer.extend(iterable._buffer)
        else:
            for value in iterable:
                self.append(value)

    def insert(self, index, value):
        i = _index(index)
        lo = (max(0, len(self) + i) if i < 0 else min(i, len(self))) * self.itemsize
        self._buffer[lo:lo] = _pack(self._code, [value])

    def pop(self, index=-1):
        value = self[index]
        del self[index]
        return value

    def remove(self, value):
        del self[self.index(value)]

    def clear(self):
        self._buffer.clear()

    def count(self, value):
        return self.tolist().count(value)

    def index(self, value, *args):
        return self.tolist().index(value, *args)

    def reverse(self):
        self._buffer[:] = _pack(self._code, self.tolist()[::-1])

    def byteswap(self):
        width = self.itemsize // 2 if self._code.startswith("Z") else self.itemsize
        for i in range(0, len(self._buffer), width):
            self._buffer[i:i+width] = self._buffer[i:i+width][::-1]

    def tolist(self):
        return _unpack(self._code, self._buffer)

    def fromlist(self, items):
        if not isinstance(items, list):
            raise TypeError("arg must be list")
        self._buffer.extend(_pack(self._code, items))

    def __repr__(self):
        values = self.tounicode() if self._code in ("u", "w") else self.tolist()
        return f"array({self._code!r}" + (", " + repr(values) if self else "") + ")"

    def tobytes(self):
        return bytes(self._buffer)

    __bytes__ = tobytes

    def frombytes(self, data):
        with memoryview(data) as view:
            if view.nbytes % self.itemsize:
                raise ValueError("bytes length not a multiple of item size")
            self._buffer.extend(view.tobytes())

    def fromfile(self, file, count):
        count = _index(count)
        if count < 0:
            raise ValueError("negative count")
        data = file.read(count * self.itemsize)
        self.frombytes(data)
        if len(data) != count * self.itemsize:
            raise EOFError("read() didn't return enough bytes")

    def tofile(self, file):
        file.write(self.tobytes())

    def tounicode(self):
        if self._code not in ("u", "w"):
            raise ValueError("not a unicode array")
        return "".join(self.tolist())

    def fromunicode(self, text):
        if self._code not in ("u", "w"):
            raise ValueError("not a unicode array")
        self._buffer.extend(_pack(self._code, text))

    def __reduce_ex__(self, protocol, /):
        extra = getattr(self, '__dict__', None) or None
        if protocol < 3:
            return type(self), (self.typecode, self.tolist()), extra
        return (_array_reconstructor,
                (type(self), self.typecode, _formats[self.typecode], self.tobytes()), extra)

    def __copy__(self):
        return array(self._code, self._buffer)

    def __deepcopy__(self, memo):
        return self.__copy__()


ArrayType = array

# Portable pickle machine format numbers. Both supported targets are little-endian.
_formats = {'B':0,'b':1,'H':2,'h':4,'I':6,'i':8,'L':10,'l':12,'Q':10,'q':12,
            'f':14,'d':16,'u':20,'w':20,'Zf':22,'Zd':24,'e':26}
_lanes = {0:'B',1:'b',2:'H',4:'h',6:'I',8:'i',10:'Q',12:'q',14:'f',16:'d',22:'Zf',24:'Zd',26:'e'}


def _array_reconstructor(cls, typecode, machine_format, data, /):
    if not isinstance(cls, type) or not issubclass(cls, array):
        raise TypeError("first argument must be a subtype of array")
    if not isinstance(typecode, str) or not isinstance(data, bytes):
        raise TypeError("expected a typecode string and bytes")
    machine_format = _index(machine_format)
    if not 0 <= machine_format <= 27 or typecode not in _formats:
        raise ValueError("invalid array typecode or machine format")
    if machine_format == _formats[typecode]:
        return array.__new__(cls, typecode, data)
    if 18 <= machine_format <= 21:
        enc = ('utf-16-le','utf-16-be','utf-32-le','utf-32-be')[machine_format-18]
        return array.__new__(cls, typecode, data.decode(enc,'surrogatepass'))
    base = machine_format if machine_format < 2 else machine_format & ~1
    a = array(_lanes[base], data)
    if base != machine_format:
        a.byteswap()
    return array.__new__(cls, typecode, a)


from collections.abc import MutableSequence, Buffer
MutableSequence.register(array)
Buffer.register(array)
