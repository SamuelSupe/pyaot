import math
from math import integer
import math.integer as exact

class Packet:
    def __bytes__(self):
        return b'\xff\x80'
    def __iter__(self):
        raise AssertionError('wrong conversion')

class Length:
    def __index__(self):
        return 2

print(exact is integer, exact.comb is math.comb, exact.isqrt.__module__)
print(integer.gcd(2**140, 3*2**90), integer.perm(11, 4), integer.comb(50, 7))
print(int.from_bytes(bytes=Packet(), signed=True), (-128).to_bytes(Length(), signed=True))
for obj in ((), [], '', b'', bytearray()):
    print((obj + obj).__rmul__(Length()))
for operation in (lambda: int.from_bytes(''), lambda: int.from_bytes(b'', bytes=b''),
                  lambda: (-1).to_bytes(0, signed=True), lambda: (1).to_bytes(1, length=2),
                  lambda: (4).to_bytes(-1), lambda: int.from_bytes(b'123', 'wrong')):
    try:
        operation()
    except Exception as err:
        print(type(err).__name__)
