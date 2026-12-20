import math
class N(int): pass
for x in (N(-5), True, 2**140):
    print(int.__ceil__(x), x.__floor__(), int.__trunc__(x), type(math.ceil(x)).__name__)
for x in (2.4, -5.5):
    print(float.__ceil__(x), x.__trunc__(), float.__floor__(x))
for n in (-29, 2**170):
    print(int.__pos__(n), int.__neg__(n), int.__invert__(n))
    print(int.__rshift__(n, 2), int.__lshift__(n, 3), int.__rlshift__(2,n), int.__rrshift__(4,n))

