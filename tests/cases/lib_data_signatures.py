import inspect, weakref
from dataclasses import dataclass, field, InitVar, fields, asdict, replace, KW_ONLY

@dataclass(slots=True, weakref_slot=True, frozen=True)
class Point:
    x: int
    _: KW_ONLY
    y: int = 2

@dataclass(slots=True, frozen=True)
class Mark(Point):
    label: str
    tags: list = field(default_factory=list)
    count: InitVar[int] = 1
    def __post_init__(self, count):
        self.tags.extend([self.label] * count)

m = Mark(3, "ok", y=9, count=2)
print(m, asdict(m), weakref.ref(m)() is m)
print([f.name for f in fields(Mark)], Mark.__match_args__)
print(inspect.signature(Mark), inspect.signature(m.__init__))
print(replace(m, x=4, tags=[]))
try:
    m.y = 4
except AttributeError as e:
    print(type(e).__name__)

def f(a, /, b: int=2, *rest, z=4, **kw) -> tuple:
    return a, b, rest, z, kw
s = inspect.signature(f)
print(s)
for binding in (s.bind(1, 2, 3, z=5, a=7), s.bind_partial(9)):
    binding.apply_defaults()
    print(binding.args, binding.kwargs, f(*binding.args, **binding.kwargs))
for call in (lambda: s.bind(a=1), lambda: s.bind(1, 2, b=3)):
    try:
        call()
    except TypeError as e:
        print(type(e).__name__)
