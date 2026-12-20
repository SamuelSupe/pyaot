import gc
import weakref
events = []
class Resource:
    def __init__(self, key):
        self.key = key
    def __del__(self):
        events.append(self.key)
def outer():
    left = Resource('left')
    right = Resource('right')
    scratch = Resource('local')
    def middle():
        def final():
            return left.key
        return final
    def hold():
        return right
    return middle(), hold, weakref.ref(scratch)
gc.disable()
read, hold, watch = outer()
print(events, watch() is None, read(), hold().key)
del hold
print(events)
del read
print(events)
gc.enable()
def make():
    def recursive(n):
        return 1 if n == 0 else recursive(n - 1) * n
    return recursive
f = make()
print(f(5), f.__closure__[0].cell_contents is f)
r = weakref.ref(f)
del f
gc.collect()
print(r() is None)
