import gc,weakref
events=[]
class A:
    @property
    def value(self):
        store.clear()
        gc.collect()
        return self.x
    def __del__(self):events.append("gone")
store=[A()]
p=weakref.proxy(store[0])
p.x=17
print(p.value)
gc.collect()
print(events)
try:print(p.x)
except ReferenceError:print("expired")

