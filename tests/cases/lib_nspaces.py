from types import MappingProxyType, SimpleNamespace
import copy, pickle
d = {"x": 1}
proxy = MappingProxyType(d)
class Capture:
    def __eq__(self, other):
        other["extra"] = 3
        return other
print(proxy == Capture(), d)
d["b"] = 4
print(proxy.__getitem__("x"), list(proxy.items()), list(reversed(proxy)))
class Bag(SimpleNamespace): pass
a = Bag([("x", 1)], y=2)
b = copy.replace(a, y=3)
print(type(b).__name__, vars(b), vars(a))
for version in range(6):
    q = pickle.loads(pickle.dumps(a, version))
    print(type(q).__name__, q == a, q is a)
c = SimpleNamespace(x=2)
c.x = c
print(c)

