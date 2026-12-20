from enum import Enum, IntEnum, IntFlag, ReprEnum, StrEnum
class E(IntEnum): ONE=1
class S(StrEnum): ONE="a"
for typ in (Enum, ReprEnum, IntEnum, E, S):
    print(typ.__name__)
    for m in ("__repr__", "__str__", "__format__", "__new__"):
        attr=getattr(typ,m)
        print(m, m in typ.__dict__, type(attr).__name__, attr is getattr(Enum,m), attr is getattr(int,m), attr is getattr(object,m))
print(repr(E.ONE), repr(S.ONE), E.ONE.__repr__(), S.ONE.__repr__())
print(E.__repr__(E.ONE), repr(E(1)))

