"""Tuple interface for Linux user and group database records."""
from operator import index


class Entry(tuple):
    __slots__ = ()
    n_unnamed_fields = 0

    def __new__(cls, sequence, dict=None):
        values = tuple(sequence)
        if len(values) != cls.n_fields:
            raise TypeError(f'{cls.__module__}.{cls.__name__}() takes a {cls.n_fields}-sequence ({len(values)}-sequence given)')
        return tuple.__new__(cls, values)

    def __repr__(self):
        items = ', '.join(f'{key}={value!r}' for key, value in zip(self._fields, self))
        return f'{type(self).__module__}.{type(self).__name__}({items})'

    def __reduce__(self):
        return type(self), (tuple(self), {})


def by_name(call, factory, prefix, key):
    if not isinstance(key, str):
        raise TypeError(f'{prefix}() argument must be str, not {type(key).__name__}')
    row = call(key.encode('utf-8', 'surrogateescape'))
    if row is None:
        raise KeyError(f'{prefix}(): name not found: {key!r}')
    return factory(row)


def by_id(call, factory, prefix, kind, key):
    value = index(key)
    if value < -1 or value > 0xffffffff:
        if kind == 'uid':
            raise KeyError(f'{prefix}(): uid not found')
        raise OverflowError('gid is less than minimum' if value < -1 else 'gid is greater than maximum')
    if value == 0xffffffff:
        value = -1
    row = call(value & 0xffffffff)
    if row is None:
        raise KeyError(f'{prefix}(): {kind} not found: {value}')
    return factory(row)
