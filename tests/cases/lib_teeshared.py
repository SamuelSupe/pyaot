import copy, weakref, gc
from itertools import tee, islice, repeat
a, b = tee(range(300))
print(sum(islice(a, 199)), next(b))
c, d = tee(a)
e = copy.copy(c)
print(next(a), next(c), next(e), sum(d), sum(a), sum(b))
p = weakref.proxy(c)
del c
gc.collect()
try: next(p)
except ReferenceError: print("released")
class Reenter:
    def __iter__(self): return self
    def __next__(self): return next(other)
it, other = tee(Reenter())
try: next(it)
except RuntimeError as exc: print(type(exc).__name__, "tee" in str(exc))
forward, lag = tee(repeat(None, 180000))
print(any(forward), next(lag))
del lag
gc.collect()
print(list(forward))

