import math
print(math.factorial(32), math.comb(30, 14), math.perm(12, 3), math.gcd(-9, 27), math.lcm(-2, 6))
print(math.isqrt(2**300 + 7), math.log2(2**1100))
print(math.fsum([1e17, 3.25, -1e17]), math.prod([1,2,3], start=4))
print(math.ceil(1.01), math.floor(-1.01), math.trunc(-1.01), math.frexp(0.375), math.ldexp(0.75, -1))
print(math.dist([1,2],[4,6]), math.hypot(3,4), math.isclose(0.1+0.2,0.3))
print(math.isnan(math.nan), math.isinf(math.inf), math.nextafter(1, 2), math.ulp(1.0))
try:
    math.sqrt(-1)
except ValueError as e:
    print(type(e).__name__)
