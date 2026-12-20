import weakref
class Point(tuple):
    __slots__ = ("label", "__weakref__")
    def __new__(cls, x, y, name):
        p = super().__new__(cls, (x, y))
        p.label = name
        return p
    def describe(self):
        return self.label + ": " + str(tuple(self))
    name = property(lambda self: self.label)
Point.name.__doc__ = "Human-readable label."
print(Point.name.__doc__, Point.name.__name__)
p = Point(3, 7, "A")
print(p.describe(), p.name, weakref.ref(p)() is p, hasattr(p, "__dict__"))
class Options(frozendict):
    mykey = property(lambda self: self["key"])
print(Options(key=5).mykey, Options(key=5) == {"key": 5})
for base in (int, bytes):
    try:
        type("Bad", (base,), {"__slots__":("value",)})
    except TypeError:
        print("blocked", base.__name__)
