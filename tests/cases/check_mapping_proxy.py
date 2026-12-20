from types import MappingProxyType
from collections.abc import Mapping
class C:
    flag = 4
ns = vars(C)
print(type(ns).__name__, ns['flag'])
C.flag = 8
print(ns['flag'], isinstance(ns, Mapping))
for f in (lambda: ns.clear(), lambda: hash(ns)):
    try: f()
    except Exception as e: print(type(e).__name__)
try:
    C.__dict__['flag'] = 20
except TypeError: print(C.flag)
data = {'a':1, 'b':2}
proxy = MappingProxyType(data)
data['c'] = 3
print(proxy, repr(proxy), len(proxy), proxy==data, proxy.copy() is data)
print(list(proxy), proxy | {'d':4}, proxy.get('b'))
print(data.keys().mapping, dict(proxy), {**proxy})
match proxy:
    case {'a': n, **rest}: print(n, rest)
