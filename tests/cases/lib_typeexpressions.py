import typing as t
from types import GenericAlias, resolve_bases, new_class, get_original_bases
import copy, pickle
T = t.TypeVar("T")
class Parameterized(GenericAlias): pass
u = int | list[T]
print(u[str], u.__parameters__ == (T,))
print(copy.deepcopy(u) == u, pickle.loads(pickle.dumps(u)) == u)
print(int | Parameterized(dict, (str, int)))
print(resolve_bases((list[int],)), resolve_bases((t.List[str],)))
print(new_class("Things", (t.List[int],), {}).__bases__)
class Record(t.NamedTuple, t.Generic[T]):
    value: T
print(get_original_bases(Record) == (t.NamedTuple, t.Generic[T]))
class Meta(type):
    __hash__ = None
class Left(metaclass=Meta): pass
try: hash(int | Left)
except TypeError as e: print(type(e).__name__)

