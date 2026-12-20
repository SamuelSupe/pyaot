import inspect
from functools import lru_cache
for f in [abs,all,any,ascii,bin,callable,chr,divmod,format,hash,hex,id,input,isinstance,issubclass,len,oct,ord,pow,print,repr,round,setattr,sorted,sum,enumerate,reversed,list,tuple,float,complex,object,property]:
    print(f.__name__,inspect.signature(f))
class Counter:
    calls=0
    def __hash__(self):
        self.calls+=1
        return 42
c=Counter()
t=(c,)
print(hash(t)==hash(t), c.calls)
@lru_cache(3)
def f(x): return 3
print(f(c), c.calls, f(c),c.calls,f.cache_info())

