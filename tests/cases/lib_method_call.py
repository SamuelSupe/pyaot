class A:
    def f(self,x): return 3*x
    def __eq__(self, other):
        if not isinstance(other,A): return NotImplemented
        return True
    __ne__=object.__ne__
    __hash__=object.__hash__
a=A()
print(a.f.__call__(2),A.f.__call__(a,3),len.__call__([2,5]))
print(object.__eq__(a,a),object.__eq__(a,A()) is NotImplemented,object.__ne__(a,[]) is NotImplemented)
print(a != A(),a != 5,hash(a)==object.__hash__(a),a.__hash__()==hash(a))
class Proxy:
    @property
    def __class__(self): return A
p=Proxy()
print(type(p) is Proxy, p.__class__ is A, isinstance(p,A),isinstance(p,Proxy))
print(a.__str__()==repr(a), '__main__.A object at' in object.__repr__(a))

