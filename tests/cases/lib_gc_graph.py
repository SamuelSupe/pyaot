import gc, weakref

class Holder(dict):
    def __init__(self):
        self.__dict__ = self

obj = Holder()
obj.key = 'ok'
ref = weakref.ref(obj)
before = [obj]
print(obj is obj.__dict__, obj['key'])
print(any(item is obj for item in gc.get_objects()))
print(any(item is before for item in gc.get_referrers(obj)))
print(any(item is obj for item in gc.get_referents(before)))
print(sorted(gc.get_referents([1, 2], {3: 4}, (0, 0, 0))))
del obj, before
gc.collect()
print(ref(), any(type(item) is Holder for item in gc.get_objects()))

def cycle():
    obj = Holder()
    obj.problem = AttributeError('missing', name='bad', obj=obj)
    print(any(v is obj for v in gc.get_referents(obj.problem)))
    return weakref.ref(obj)
ref = cycle()
gc.collect()
print(ref() is None)
for generation in (-2, 3, 1.5, "1"):
    try:
        gc.get_objects(generation=generation)
    except (ValueError, TypeError) as error:
        print(type(error).__name__)
