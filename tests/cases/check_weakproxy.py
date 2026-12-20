import gc, weakref as w
class Box:
    def __init__(self): self.data=[3,5]
    def __getitem__(self,k):return self.data[k]
    def __setitem__(self,k,v):self.data[k]=v
    def __delitem__(self,k):del self.data[k]
    def __len__(self):return len(self.data)
    def __iter__(self):return iter(self.data)
    def __add__(self,other):return self.data[0]+other
    def __str__(self):return str(self.data)
    def __lt__(self,other):return self.data[0]<other
b=Box()
p=w.proxy(b)
r=w.ref(b)
print(type(p) is w.ProxyType,isinstance(p, Box),p.__class__ is Box,callable(p),p is w.proxy(b))
print(b is p,b == p,p == b, len(p),list(p),p[1],5 in p,p+2,p<4)
p[1]=9
del p[0]
p.a=2
print(b.a,b.data,str(p),p in [b])
del p.a
print(hasattr(b,"a"),w.getweakrefcount(b),w.getweakrefcount(p))
try:hash(p)
except TypeError as e:print(e)
events=[]
q=w.proxy(b,lambda dead:events.append(dead is q))
del b
gc.collect()
print(r() is None,events)
for fn in [lambda: q.a,lambda:bool(q),lambda:len(q),lambda:list(q),lambda:q+1,lambda:q==p]:
    try:fn()
    except ReferenceError as e:print(type(e).__name__)
def f(x,*,y=2):return x+y
q=w.proxy(f)
print(type(q) is w.CallableProxyType,callable(q),q(2,y=4))
del f
gc.collect()
try:q(2)
except ReferenceError as e:print(type(e).__name__)

