import abc, inspect, io
from typing import Any, NamedTuple, Protocol, Generic, TypeVar, final, runtime_checkable
from typing import SupportsAbs, SupportsRound, SupportsBytes
class Mock(Any): pass
print(isinstance(Mock(), Mock), repr(Mock))
T = TypeVar('T')
class Pair(Generic[T], NamedTuple):
    x: T
    y: T
print(Pair[int](2, 4), Pair.__base__, Pair.__bases__)
class Service(abc.ABC): pass
Service.register(Mock)
print(issubclass(Mock, Service), isinstance(Mock(), Service))
Service._abc_registry_clear()
print(issubclass(Mock, Service))
class Methods:
    @final
    @classmethod
    def make(cls): return cls()
print(inspect.getattr_static(Methods, "make").__final__, isinstance(Methods.make(), Methods))
print(isinstance(2, SupportsAbs), isinstance(2.5, SupportsRound), isinstance(b'', SupportsBytes))
@runtime_checkable
class Reader(io.Reader[str], Protocol):
    def read(self, size=-1, /) -> str: ...
print(isinstance(io.StringIO("ok"), Reader))

