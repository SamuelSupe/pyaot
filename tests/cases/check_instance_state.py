import weakref,gc
class A: pass
a=A()
a.x=3
old=vars(a)
d={'y':4}
a.__dict__=d
print(vars(a) is d,hasattr(a,'x'), a.y,old)
a.z=9
del a.y
print(d)
a.__dict__=old
print(a.x,old is vars(a))
try:a.__dict__=[]
except TypeError:print('dictionary only')
del a.__dict__
print(vars(a),old)
class D(dict):pass
m=D(test=8)
a.__dict__=m
print(a.test,vars(a) is m)
a.test=10
print(m)
r=weakref.ref(a)
a.loop=a
del old,m,a
gc.collect()
print(r() is None)
class S:__slots__=()
try:S().__dict__={}
except AttributeError:print('slots')
