import gc, weakref
events = []
class X:
    def value(self):
        return 42
x, y = X(), X()
f = weakref.finalize(x, events.append, 'final')
print(f.alive, f.peek()[0] is x, f.atexit)
g = weakref.finalize(y, events.append, 'discarded')
print(g.detach()[0] is y, g.alive, g())
h = weakref.finalize(y, pow, 2, 5)
print(h(), h.alive, h())
d = weakref.WeakKeyDictionary({x:1, y:2})
v = weakref.WeakValueDictionary(x=x, y=y)
s = weakref.WeakSet([x, y])
m = weakref.WeakMethod(x.value)
print(d[x], v['y'] is y, len(s), m()())
del x
gc.collect()
print(f.alive, events, m(), sorted(d.values()), list(v), len(s))
del y
gc.collect()
print(len(d), len(v), len(s))
