import gc
events = []
kept = []
gc.disable()
print(gc.isenabled())
class Item:
    def __init__(self, key, keep):
        self.key = key
        self.keep = keep
    def __del__(self):
        events.append(self.key)
        if self.keep:
            kept.append(self)
            gc.collect()
x = Item('bare', False)
del x
print(events)
x = Item('cycle', True)
x.back = x
del x
gc.collect()
print(events, kept[0] is kept[0].back, gc.is_finalized(kept[0]))
kept.clear()
gc.collect()
print(events)
class Base: pass
class Derived(Base): pass
y = Derived()
Base.__del__ = lambda self: events.append('added')
del y
del Base.__del__
z = Derived()
del z
print(events)
gc.enable()
print(gc.isenabled())
