import pickle, builtins
import collections.abc
for seq in [[3,4,5],(1,2),b'abc','艺术👋',range(0,8,3),range(2**63-2,2**63-1,2),range(2**65,2**65+6)]:
    it=iter(seq)
    print(type(it).__name__,next(it),list(pickle.loads(pickle.dumps(it))),list(it),type(it).__name__)
it=iter(range(12))
it.__setstate__(7)
print(next(it),list(it))
class K:
    def __hash__(self): return hash('iter')
    def __eq__(self, other):
        list(cursor)
        return other=='iter'
cursor=iter('native')
orig=iter
del builtins.iter
try:
    builtins.__dict__[K()]=orig
    f,args=cursor.__reduce__()
    print(f is orig,args,list(cursor))
finally:
    del builtins.__dict__['iter']
    builtins.iter=orig
class Cursor:
    inside=False
    def __call__(self):
        if self.inside: return 0
        self.inside=True
        list(again)
        return 1
again=iter(Cursor(),0)
print(isinstance(again,collections.abc.Iterator),next(again,None))
print(next(iter(tuple[int])).__unpacked__)

