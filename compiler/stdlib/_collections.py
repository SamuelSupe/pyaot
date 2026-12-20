"""Container primitives for collections. Ordered views use the map's native mutation counter."""
from _types import _ordered_change, _ordered_view
from _collections_abc import MutableMapping as _Mapping
from reprlib import recursive_repr as _recursive_repr
from operator import eq as _eq
import sys as _sys


def __getattr__(name):
    if name in ('defaultdict', 'deque', '_count_elements', '_deque_iterator', '_deque_reverse_iterator'):
        import collections
        return getattr(collections, name)
    raise AttributeError(name)


class OrderedDict(dict):
    """Dictionary with order-sensitive equality and movable entries."""
    __module__ = "collections"
    __slots__ = ('__links', '__dict__', '__weakref__')

    def __new__(cls, /, *args, **kw):
        self = dict.__new__(cls)
        self.__links = {}
        return self

    def __init__(self, other=(), /, **kw):
        self.__update(other, **kw)

    update = __update = _Mapping.update

    def __setitem__(self, key, value):
        _ordered_change(self, self.__links, key, "set", value)

    def __delitem__(self, key):
        _ordered_change(self, self.__links, key, "pop")

    def __iter__(self):
        return iter(_ordered_view(self, "keys"))

    def __reversed__(self):
        return reversed(_ordered_view(self, "keys"))

    def keys(self):
        return _ordered_view(self, "keys")

    def values(self):
        return _ordered_view(self, "values")

    def items(self):
        return _ordered_view(self, "items")

    def move_to_end(self, key, last=True):
        _ordered_change(self, self.__links, key, "last" if last else "first")

    def clear(self):
        dict.clear(self)
        self.__links.clear()

    __marker = object()

    def pop(self, key, default=__marker):
        if default is self.__marker:
            return _ordered_change(self, self.__links, key, "pop")
        return _ordered_change(self, self.__links, key, "pop", default)

    def popitem(self, last=True):
        if not self:
            raise KeyError("dictionary is empty")
        key = next(reversed(self) if last else iter(self))
        return key, _ordered_change(self, self.__links, key, "pop")

    def setdefault(self, key, default=None):
        if key in self:
            return self[key]
        self[key] = default
        return default

    @_recursive_repr()
    def __repr__(self):
        if not self:
            return type(self).__name__ + "()"
        # Explicit calls to the dict base can bypass OrderedDict's methods.
        for k in self.__links:
            if k not in self:
                raise KeyError(k)
        return type(self).__name__ + "(" + dict.__repr__(self) + ")"

    def __sizeof__(self):
        return _sys.getsizeof(self.__dict__) + _sys.getsizeof(self.__links) * 2

    def __reduce__(self):
        state = self.__getstate__()
        if isinstance(state, tuple):
            attrs, slots = state
            slots = slots.copy()
            slots.pop('_OrderedDict__links', None)
            state = (attrs, slots) if slots else attrs
        return type(self), (), state, None, iter(self.items())

    def __ne__(self, other):
        result = self.__eq__(other)
        return NotImplemented if result is NotImplemented else not result

    def copy(self):
        'od.copy() -> a shallow copy of od'
        return self.__class__(self)

    @classmethod
    def fromkeys(cls, iterable, value=None):
        '''Create a new ordered dictionary with keys from iterable and values set to value.
        '''
        self = cls()
        for key in iterable:
            self[key] = value
        return self

    def __eq__(self, other):
        '''od.__eq__(y) <==> od==y.  Comparison to another OD is order-sensitive
        while comparison to a regular mapping is order-insensitive.

        '''
        if isinstance(other, OrderedDict):
            return (dict.__eq__(self, other) and all(map(_eq, self, other))
                    and len(self) == len(other))
        return dict.__eq__(self, other)

    def __ior__(self, other):
        self.update(other)
        return self

    def __or__(self, other):
        if not isinstance(other, (dict, frozendict)):
            return NotImplemented
        new = self.__class__(self)
        new.update(other)
        return new

    def __ror__(self, other):
        if not isinstance(other, (dict, frozendict)):
            return NotImplemented
        new = self.__class__(other)
        new.update(self)
        return new

