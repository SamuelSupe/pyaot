import gc

seen = []
class History(dict):
    def __del__(self):
        seen.append("released")

for what in ("keys", "values", "items"):
    seen.clear()
    d = History(a=1, b=2)
    v = getattr(d, what)()
    it = iter(v)
    del d, v
    gc.collect()
    print(what, seen.copy(), next(it), list(it))
    del it
    gc.collect()
    print(seen)

print(type(History.fromkeys([1, 2])).__name__)
print(type(dict.fromkeys(range(3))).__name__)

class Frozen(frozendict):
    pass
import pickle
data = Frozen(one=1, two=2)
print(hash(data) == hash(frozenset(data.items())))
for p in range(pickle.HIGHEST_PROTOCOL + 1):
    try:
        value = pickle.loads(pickle.dumps(data, p))
        print(p, type(value).__name__, data == value)
    except Exception as e:
        print(p, type(e).__name__)

