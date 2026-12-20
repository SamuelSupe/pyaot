events = []
class Box:
    @property
    def keys(self):
        events.append('keys')
        return lambda: ['a', 'b']
    def __getitem__(self, key):
        events.append(key)
        return key*2
def foo(**kw): print(kw)
foo(**Box())
print({**Box(), 'x':1})
print(events)
pairs = [('k',1)]
print(dict(pairs))
try: print({**pairs})
except TypeError: print("mapping required")
try: foo(a=1,**Box())
except TypeError: print(events)
try: foo(**{3:4})
except TypeError: print("keywords")
