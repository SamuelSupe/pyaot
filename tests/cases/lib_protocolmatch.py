from typing import Protocol, runtime_checkable, get_protocol_members
@runtime_checkable
class P(Protocol):
    x: int
    __match_args__ = ("x",)
class A:
    def __init__(self):
        self.x = 12
class Outer:
    def match(self, item):
        match item:
            case A(__hidden=value):
                return value
a = A()
setattr(a, "__hidden", "found")
print(sorted(get_protocol_members(P)), Outer().match(a))
match a:
    case P(x): print(x)
class MyInt(int):
    pass
for obj in [MyInt(37), frozendict(key=3)]:
    match obj:
        case MyInt(m): print(m)
        case frozendict(m): print(m)

