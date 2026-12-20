"""An implicit binary method lookup treats a missing descriptor as absent."""
import operator

class Missing(AttributeError):
    pass

def missing(self):
    raise Missing("binding")

class MissingOps:
    __eq__ = __ne__ = __lt__ = __le__ = __gt__ = __ge__ = property(missing)
    __add__ = property(missing)

class Other:
    def __eq__(self, other):
        return 'other'
    def __gt__(self, other):
        return 42

class FailCall:
    def __eq__(self, value):
        raise AttributeError("call")

class FailLookup:
    @property
    def __eq__(self):
        raise RuntimeError("lookup")

a, b = MissingOps(), MissingOps()
for fn in [operator.eq, operator.ne, operator.lt, operator.le, operator.gt, operator.ge, operator.add]:
    try:
        print(fn(a,b), fn(a,a))
    except Exception as e:
        print(type(e).__name__)
print(a == Other(), a < Other())
for obj in [a, FailCall(), FailLookup()]:
    for fn in (operator.eq, lambda v, w: v.__eq__(w)):
        try:
            print(fn(obj,obj))
        except Exception as e:
            print(type(e).__name__, str(e))

class Base:
    __slots__ = ("z",)
    y = 0

class Child(Base):
    __slots__ = ()

class Normal(Base):
    pass

class Custom(Base):
    __slots__ = ()
    def __setattr__(self, name, value):
        super().__setattr__(name, value)

for cls in [Base, Child, Normal, Custom]:
    obj = cls()
    for k in ("x", "y", "z"):
        for f in [lambda: delattr(obj,k), lambda: setattr(obj,k,5), lambda: getattr(obj,k)]:
            try:
                print(f())
            except AttributeError as e:
                print(str(e), e.name, e.obj is obj)
