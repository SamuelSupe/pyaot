"""Binary records. Primitive packing and ABI alignment are native operations."""
from _struct import error, calcsize, pack, pack_into, unpack, unpack_from as _unpack_from

__all__ = ["error", "calcsize", "pack", "pack_into", "unpack", "unpack_from", "iter_unpack", "Struct"]


def unpack_from(format, /, buffer, offset=0):
    return _unpack_from(format, buffer, offset)


def _format(format):
    return format


def _set_format(obj, spec):
    # Validate before assignment. An unsuccessful reinitialization must leave
    # the previous layout usable.
    size = calcsize(spec)
    obj._format = bytes.decode(spec, "ascii") if isinstance(spec, bytes) else str.__str__(spec)
    obj._size = size


def _warn(message, category):
    from warnings import warn
    warn(message, category, stacklevel=3)


class Struct:
    __slots__ = ("_format", "_size", "_initialized", "__weakref__")

    def __new__(cls, /, *args, **kwargs):
        obj = object.__new__(cls)
        obj._size = -1
        obj._initialized = False
        if cls.__new__ is not Struct.__new__:
            _set_format(obj, _format(*args, **kwargs))
            return obj
        try:
            spec = _format(*args, **kwargs)
        except TypeError:
            if cls.__init__ is not Struct.__init__:
                n = len(args) + len(kwargs)
                _warn(f"Struct() takes at most 1 argument ({n} given)" if n > 1
                      else "Struct() missing required argument 'format' (pos 1)", DeprecationWarning)
        else:
            try:
                _set_format(obj, spec)
            except (ValueError, TypeError, error) as e:
                if cls.__init__ is Struct.__init__:
                    raise
                _warn(f"Invalid 'format' argument for Struct.__new__(): {e}", DeprecationWarning)
        return obj

    def __init__(self, /, *args, **kwargs):
        if self._initialized or self._size < 0 or type(self).__init__ is not Struct.__init__:
            spec = _format(*args, **kwargs)
            if self._size < 0:
                _set_format(self, spec)
            elif not ((isinstance(spec, str) and str.__eq__(spec, self._format)) or
                      (isinstance(spec, bytes) and bytes.__eq__(spec, self._format.encode("ascii")))):
                if self._initialized:
                    _warn("Re-initialization of Struct by calling the __init__() method "
                          "will not work in future Python versions", FutureWarning)
                else:
                    _warn("Different format arguments for __new__() and __init__() "
                          "methods of Struct", FutureWarning)
                _set_format(self, spec)
        self._initialized = True

    @property
    def size(self):
        return self._size

    @property
    def format(self):
        return self._format

    def _checked(self):
        if self._size < 0:
            raise RuntimeError("Struct object is not initialized")
        return self._format

    def __sizeof__(self):
        return type(self).__basicsize__ + len(self._checked())

    def __repr__(self):
        return f"Struct({self._checked()!r})"

    def pack(self, /, *values):
        return pack(self._checked(), *values)

    def unpack(self, /, buffer):
        return unpack(self._checked(), buffer)

    def pack_into(self, buffer, offset, /, *values):
        return pack_into(self._checked(), buffer, offset, *values)

    def unpack_from(self, /, buffer, offset=0):
        return _unpack_from(self._checked(), buffer, offset)

    def iter_unpack(self, /, buffer):
        spec = self._checked()
        if not self._size:
            raise error("cannot iteratively unpack with a struct of length 0")
        with memoryview(buffer) as view:
            if not view.c_contiguous:
                raise BufferError("underlying buffer is not C-contiguous")
            if view.nbytes % self._size:
                raise error("iterative unpacking requires a buffer of a multiple of the struct size")
            it = object.__new__(_unpack_iterator)
            it._spec = spec
            it._width = self._size
            it._view = view.cast("B")
            it._pos = 0
            return it


class _unpack_iterator:
    __slots__ = ("_view", "_spec", "_width", "_pos")

    def __new__(cls, /, *args, **kwargs):
        raise TypeError("cannot create '_struct.unpack_iterator' instances")

    def __iter__(self):
        return self

    def __length_hint__(self):
        if self._view is None:
            return 0
        return (self._view.nbytes - self._pos) // self._width

    def __next__(self):
        view = self._view
        if view is None:
            raise StopIteration
        if self._pos == view.nbytes:
            self._view = None
            view.release()
            raise StopIteration
        record = _unpack_from(self._spec, view, self._pos)
        self._pos += self._width
        return record


def iter_unpack(format, /, buffer):
    return Struct(format).iter_unpack(buffer)

