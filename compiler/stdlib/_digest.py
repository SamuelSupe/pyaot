"""Common API for the linked, incremental digest types."""
from _types import _freeze_type

# Publicly queryable CPython compatibility constant. This runtime has no
# shared Python heap or GIL and does not release a lock at this threshold.
_GIL_MINSIZE = 2048


@_freeze_type
class Digest:
    __slots__ = ("_state",)

    def __init__(self, *args, **kwargs):
        self._state = self._constructor(*args, **kwargs)

    @property
    def name(self):
        return self._state.name

    @property
    def digest_size(self):
        return self._state.digest_size

    @property
    def block_size(self):
        return self._state.block_size

    def update(self, data, /):
        self._state.update(data)

    def copy(self):
        other = object.__new__(type(self))
        other._state = self._state.copy()
        return other

    def digest(self, *args):
        return self._state.digest(*args)

    def hexdigest(self, *args):
        return self._state.hexdigest(*args)

    def __repr__(self):
        return repr(self._state)


class Mac(Digest):
    __slots__ = ()

    def __new__(cls, *args, **kwargs):
        raise TypeError(f"cannot create '{cls.__module__}.HMAC' instances")

    @property
    def name(self):
        return "hmac-" + self._state.name

    def __repr__(self):
        return f"<{self._state.name} HMAC object @ {id(self):#x}>"


def _wrap(state, cls):
    instance = object.__new__(cls)
    instance._state = state
    return instance
