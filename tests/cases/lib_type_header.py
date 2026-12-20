class __Outer: pass

def parent(arg):
    class Base:
        captured = staticmethod(arg)
    return Base

class Collection[__T, __U: __T, V: __Outer](
    parent(lambda: __T), parent(lambda: __Outer),
    parent([__T for _ in range(2)]), parent(tuple(__T for _ in range(2)))
):
    element = __T
    def is_element(self, value):
        return value is __T

t, u, v = Collection.__type_params__
a, b, c, d, *_ = Collection.__bases__
print(t.__name__, u.__bound__ is t, v.__bound__ is __Outer, Collection.element is t)
print(a.captured() is t, b.captured() is __Outer, c.captured == [t, t], d.captured == (t, t))
print(Collection().is_element(t), Collection().is_element(v))

def build():
    Name = str
    class A:
        Name = int
        class B[P](Name):
            attr = Name
    return A.B
B = build()
print(B.__bases__[0] is int, B.attr is str)

