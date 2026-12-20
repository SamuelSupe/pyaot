import weakref
import gc
class Key: pass
class Listener(weakref.ref):
    def __init__(self, obj, cb=None, label="listener"):
        super().__init__(obj, cb)
        self.label = label
    def __call__(self):
        return super().__call__()
events = []
k = Key()
r = Listener(k, lambda ref: events.append((ref.label, ref())), label="x")
plain = weakref.ref(k)
print(weakref.getweakrefcount(k), r is plain, r == plain, r() is k)
del k
gc.collect()
print(plain(), r(), events)
class C:
    def square(self, x): return x * x
obj = C()
m = weakref.WeakMethod(obj.square, lambda _: events.append("gone"))
print(isinstance(m, weakref.ReferenceType), m()(4))
items = weakref.WeakValueDictionary(key=obj)
print(list(items), len(items.valuerefs()))
del obj
gc.collect()
print(m(), list(items), events)

