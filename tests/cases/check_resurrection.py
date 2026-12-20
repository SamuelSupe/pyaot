import weakref, gc
gc.disable()
seen = []
survivors = []
class T:
    def __init__(self, key):
        self.key = key
    def __del__(self):
        seen.append('del ' + self.key)
        survivors.append(self)
def clear(r):
    seen.append('weak')
t = T('rc')
w = weakref.ref(t, clear)
del t
print(seen, w() is survivors[0], gc.is_finalized(w()))
survivors.clear()
print(seen, w())
t = T('cycle')
t.self = t
w = weakref.ref(t, clear)
del t
gc.collect()
print(seen, w(), survivors[0] is survivors[0].self)
v = weakref.ref(survivors[0], clear)
survivors.clear()
gc.collect()
print(seen, v())
gc.enable()
