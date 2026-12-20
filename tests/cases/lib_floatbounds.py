from math import copysign, isinf, isnan
import warnings

def parts(z):
    return tuple("nan" if isnan(p) else ("+" if copysign(1, p) > 0 else "-") + ("inf" if isinf(p) else abs(p).hex()) for p in (z.real, z.imag))

for text in ("0x.8p1", "-0p9999999999999999999999", "0x1p-1075",
             "0x1.0000000000001p-1075", "0x1.fffffffffffffp1023",
             "0x1.fffffffffffff8p1023", "0x1.00000000000008p0",
             "0x1.00000000000018p0", "1p99999999999999999999", "1p-99999999999999999999"):
    try:
        print(text, float.fromhex(text).hex())
    except Exception as e:
        print(text, type(e).__name__)

class F(float): pass
print(type(F.from_number(4)).__name__, float(memoryview(b"3.5")))
inf, nan = float("inf"), float("nan")
for x in (1., -1., 0., -0.):
    for z in (complex(inf, inf), complex(-inf, nan), complex(nan, -inf), complex(-2., 0.), complex(0., -3.)):
        print(parts(x / z))

class BadIndex:
    def __index__(self): return True
with warnings.catch_warnings(record=True) as events:
    warnings.simplefilter("always")
    print(int(BadIndex()), [w.category.__name__ for w in events])

