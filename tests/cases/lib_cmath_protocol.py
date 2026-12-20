import math,cmath
class Point:
    def __complex__(self):
        return 3 + 4j
class Real:
    def __float__(self):
        return 5.0
class Index:
    def __index__(self):
        return 9
for value in (Point(),Real(),Index(),2,1j):
    print(cmath.isfinite(value), abs(cmath.sqrt(value)**2-complex(value)) < 1e-10)
print(cmath.polar(Point())[0],cmath.sqrt(-4),cmath.sqrt(complex(-4,-0.0)))
print(cmath.phase(complex(-1,-0.0)) == -math.pi, cmath.log(8,2).real)
print(cmath.isclose(1j, 1j+1e-14), cmath.isclose(-1e-12j,0,abs_tol=1e-11))
print(cmath.isclose(cmath.infj,cmath.infj),cmath.isinf(cmath.infj),cmath.isnan(cmath.nanj))
for f,args in ((cmath.log,(1,1)),(cmath.exp,(1000,)),(cmath.sqrt,('4',)),(cmath.atan,(1j,))):
    try: print(f(*args))
    except Exception as e: print(type(e).__name__)
try: cmath.isclose(1,2,rel_tol=-1)
except ValueError as e: print(type(e).__name__)
