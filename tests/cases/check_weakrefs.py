import weakref as w
import gc
events = []
class X:
    def __eq__(self, other):
        return isinstance(other, X)
    def __hash__(self):
        return 123
def one(ref):
    events.append(('one', ref(), ref.__callback__))
def two(ref):
    events.append(('two', ref()))
x = X()
y = X()
a = w.ref(x, one)
b = w.ref(x, two)
r = w.ref(x)
s = w.ref(y)
print(isinstance(r, w.ReferenceType), r is w.ref(x), x.__weakref__ is r, callable(r))
print(r == s, hash(r), a.__callback__ is one, r() is x)
print(w.getweakrefcount(x), len(w.getweakrefs(x)))
del x
print(events, r(), hash(r), r == s, a == b, a == a)
try:
    print(hash(a))
except TypeError:
    print('expired')
del y
for o in (1, 'a', None, [], {}, (1, 2)):
    try:
        w.ref(o)
    except TypeError:
        print(type(o).__name__)
class A:
    __slots__ = ('x',)
class B(A):
    __slots__ = ('__weakref__',)
try:
    w.ref(A())
except TypeError:
    print('no refs')
v = B()
print(w.ref(v)() is v)
