import warnings
warnings.simplefilter("ignore", RuntimeWarning)
class Key:
    def __hash__(self):
        return hash("__repr__")
    def __eq__(self, rhs):
        raise ZeroDivisionError("slot")
class Parent:
    pass
class Middle(Parent):
    pass
Child = type('Child', (Middle,), {Key(): 'other'})
for op in ("set","delete"):
    try:
        if op == "set":
            Parent.__repr__ = lambda self: "updated"
        else:
            del Parent.__repr__
    except ZeroDivisionError as e:
        print(op, type(e).__name__)
    print("__repr__" in vars(Parent))
try:
    Middle.__repr__ = lambda self: "middle"
except ZeroDivisionError:
    print("middle committed")
Parent.__repr__ = lambda self: "parent"
print(repr(Parent()), repr(Middle()))
try:
    Child.__repr__ = lambda self: "child"
except ZeroDivisionError:
    print("direct")
print("__repr__" in [k for k in vars(Child) if type(k) is str])
