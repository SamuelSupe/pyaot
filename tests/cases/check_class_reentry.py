class Base:
    def f(self): return "base"
class Alt:
    def f(self): return "alternate"
class Special:
    def __hash__(self):
        self.__class__=Alt
        return 16
    def f(self): return "old"
b=Special()
print(hash(b),type(b).__name__,b.f())
class Descriptor:
    def __get__(self,obj,owner):
        self.__class__=Base
        return 12
class Holder: attr=Descriptor()
h=Holder()
print(h.attr, h.attr.f())
class A:
    __slots__=("x",)
    def f(self):return self.x+10
class B:
    __slots__=("x",)
    def f(self):return self.x+20
class C(A):
    __slots__=()
a=C()
a.x=5
print(a.f())
C.__bases__=(B,)
print(a.f(),a.x)

