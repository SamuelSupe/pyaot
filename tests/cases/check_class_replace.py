import weakref, gc
events=[]
class First:
    def label(self):return "first"
class Second:
    def label(self):return "second"
    def __del__(self):events.append(self.label())
class X:
    __slots__=('a','b')
class Y:
    __slots__=('b','a')
class Z:
    __slots__=('c','d')
obj=First()
obj.v=4
r=weakref.ref(obj)
old=obj.label
obj.__class__=Second
print(type(obj).__name__,obj.v,obj.label(),old(),isinstance(obj,Second),isinstance(obj,First),r() is obj)
for wrong in [X,dict,42]:
    try: obj.__class__=wrong
    except TypeError: print("blocked",type(obj).__name__)
a=X()
a.a,a.b=1,2
a.__class__=Y
print(a.a,a.b,type(a).__name__)
try:a.__class__=Z
except TypeError: print("slots",a.a,a.b)
class L(list):pass
class LL(list):pass
x=L([1,2,3])
x.__class__=LL
x.append(4)
print(type(x).__name__,x)
del old
del obj
gc.collect()
print(events,r() is None)
