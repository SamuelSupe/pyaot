class Index:
    def __index__(self): return 3
class Real:
    def __float__(self): return -2.5
    def __complex__(self): return 3+4j
    def __round__(self, ndigits=0): return ndigits, 'rounded'
class Mod:
    def __divmod__(self, other): return 9, other
    def __rdivmod__(self, other): return 7, other
    def __pow__(self, exp, mod=None): return 'pow', exp, mod
    def __rpow__(self, base, mod=None): return 'reversed', base, mod
print(int(Index()), float(Index()), complex(Index()), hex(Index()), bin(Index()), list(range(Index())))
print(float(Real()), complex(Real()), round(Real()), round(Real(), ndigits=4))
print(divmod(Mod(),17),divmod(5,Mod()))
print(pow(Mod(), 4), pow(Mod(), 3, 5), pow(10, Mod(), 13))
print(pow(base=2,exp=7,mod=13),pow(3,-1,11),pow(4,-1,-7),pow(-1,-3,1),pow(3,5,-7))
for call in (lambda: pow(2,3,4,mod=4),lambda: round(1,2,ndigits=1),lambda: complex(1,real=2),lambda: sum([1],2,start=3),lambda: complex(real='1')):
    try: print(call())
    except TypeError: print('duplicate or invalid')
