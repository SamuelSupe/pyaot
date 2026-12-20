class A:
    def f(self):
        return "original"

class B:
    def f(self):
        return "new"

class C(A):
    def f(self):
        return "child-" + super().f()

class D(C):
    pass

x = D()
previous = x.f
print(x.f(), [c.__name__ for c in D.__mro__])
C.__bases__ = (B,)
print(x.f(), previous(), isinstance(x, A), isinstance(x, B))
print([c.__name__ for c in D.mro()])
print(C in A.__subclasses__(), C in B.__subclasses__())
C.f = lambda self: "override"
print(x.f())
del C.f
print(x.f())
try:
    B.__bases__ = (C,)
except TypeError:
    print("cycle rejected", x.f())
try:
    C.__bases__ = (A, A)
except TypeError:
    print("duplicate rejected", x.f())

class P:
    pass
class Q:
    pass
class Left(P):
    pass
class Right(Q, P):
    pass
class Leaf(Left, Right):
    pass
try:
    Left.__bases__ = (P, Q)
except TypeError:
    print([c.__name__ for c in Left.__mro__])
    print([c.__name__ for c in Leaf.__mro__])
