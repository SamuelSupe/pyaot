import inspect
from collections.abc import Mapping,MutableSequence,Collection,Iterable,Sequence
from contextlib import ExitStack, AbstractContextManager, contextmanager
class Data(Mapping):
    def __init__(self):self.values_by_id={'aa':3,'bb':5}
    def __iter__(self):return iter(self.values_by_id)
    def __getitem__(self,k):return self.values_by_id[k]
    def __len__(self):return len(self.values_by_id)
d=Data()
print(d.get('aa'),d.get('other',42), list(d.items()),list(d.values()),d=={'aa':3,'bb':5},isinstance(d,Collection))
class Items(MutableSequence):
    def __init__(self): self.a=[]
    def __getitem__(self,i):return self.a[i]
    def __setitem__(self,i,v):self.a[i]=v
    def __delitem__(self,i):del self.a[i]
    def __len__(self):return len(self.a)
    def insert(self,i,v):self.a.insert(i,v)
l=Items()
l.append(1)
l.extend([7,4,7])
l.reverse()
print(list(l),l.index(4),l.count(7),l.pop())
print(issubclass(list,Sequence),issubclass(Sequence,Collection),issubclass(Mapping,Iterable))
class Lazy:
    @property
    def bad(self):
        raise ValueError('do not evaluate')
    def __getattr__(self,name): raise RuntimeError('no')
    def __enter__(self):return self
    def __exit__(self,*err):print('cleanup')
o=Lazy()
print(isinstance(inspect.getattr_static(o,'bad'),property),inspect.getattr_static(o,'missing',42))
print(isinstance(o,AbstractContextManager))
with ExitStack() as st:
    print(st.enter_context(o) is o)
    st.callback(print,'done')
