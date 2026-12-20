import math
from fractions import Fraction
class Indexed:
    def __index__(self): return 2**2048
print(math.log2(Indexed()), math.sqrt(Fraction(9,4)), math.gcd(Indexed(),60))
print(math.hypot(0.5,1.5,1.5),math.dist([0.5,1.5,1.5],[0]*3))
print(math.hypot(5e-324,1e-323), math.hypot(1e308,1e308))
for x in [-0.,0.,-1., math.inf,5e-324]:
    print(math.signbit(x),math.isnormal(x),math.issubnormal(x))
print(math.fmin(-0.,0.),math.fmax(-0.,0.),math.fmax(1,math.nan))
for f,x in [(math.log,-1),(math.log,-1.5),(math.sqrt,-2),(math.atanh,1)]:
    try:f(x)
    except Exception as e: print(str(e))

