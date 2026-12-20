import gc, weakref
class A(type):
    def __repr__(self):
        return self.__name__
class B(type):
    def __repr__(self):
        return 'category ' + self.__name__
class C(metaclass=A):
    pass
print(C, type(C).__name__)
C.__class__ = B
print(C, type(C).__name__, isinstance(C, B))
class SelfType(type):
    def __new__(m, name, bases, ns):
        value = super().__new__(m, name, bases, ns)
        value.__class__ = value
        return value
    def __repr__(self):
        return '<' + self.__name__ + '>'
class Flag(SelfType, metaclass=SelfType): pass
print(type(Flag) is Flag, repr(Flag), {Flag: 5}[Flag])
class Other: pass
for obj, cls in [(C, Other), (int, B), (Flag, type)]:
    try:
        obj.__class__ = cls
    except TypeError:
        print('not compatible')
    else:
        print('compatible')
def local():
    class Tag(SelfType, metaclass=SelfType): pass
    return weakref.ref(Tag)
ref = local()
gc.collect()
print(ref() is None)
