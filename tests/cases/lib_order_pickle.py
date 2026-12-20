from collections import OrderedDict, deque
import copy, pickle
class Tagged(OrderedDict):
    pass
class Buffer(deque):
    __slots__ = ('tag',)

d = Tagged(a=1, b=2, c=3)
d.tag = 'items'
v = d.items()
i = iter(d)
print(next(i))
d.move_to_end('c', last=False)
try: print(next(i))
except RuntimeError as e: print(type(e).__name__)
print(list(v), list(reversed(v)), d.popitem(last=False))
d['d'] = 4
print(list(d), list(copy.copy(d).items()))
q = Buffer([1,2,3], 4)
q.tag = d
for protocol in (2, 4, pickle.HIGHEST_PROTOCOL):
    out = pickle.loads(pickle.dumps(q, protocol))
    print(out.maxlen, list(out), out.tag.tag, list(out.tag.items()))

