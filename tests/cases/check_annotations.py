from typing import get_args, get_origin

seen = []
def touch(x):
    seen.append(x)
    return int

def f(a: touch('a'), *args: str, flag: bool = False, **kw: bytes) -> Later:
    return a

print('declared', seen)
try:
    print(f.__annotations__)
except NameError:
    print('not yet', seen)
class Later:
    marker = str
    def method(self, x: marker) -> list[int]:
        pass
types = f.__annotations__
print(list(types), types['a'] is int, types['return'] is Later, seen)
print(f.__annotations__ is types, seen)
print(Later.method.__annotations__)
def echo[T: int](x: T) -> T:
    return x, T
t = echo.__type_params__[0]
print(t.__name__, t.__bound__, echo(7)[1] is t, echo.__annotations__['x'] is t)
class Box[T]:
    def parameter(self):
        return T
print(Box[int]().parameter() is Box.__type_params__[0])
type Bag[T] = dict[str, list[T]]
print(Bag.__name__, Bag.__type_params__[0].__name__)
print(Bag.__value__, get_origin(Bag.__value__) is dict, get_args(Bag.__value__)[0] is str)
print(isinstance('s', str | int), isinstance(None, str | None), int | None)
