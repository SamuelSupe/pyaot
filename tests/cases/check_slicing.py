class Idx:
    def __init__(self, pos): self.pos = pos
    def __index__(self):
        print("get", self.pos)
        return self.pos
print(list(range(10))[Idx(1):Idx(8):Idx(3)])
print("xy"*Idx(3), range(9)[Idx(-1)])
print(slice(Idx(-5), Idx(8), Idx(2)).indices(Idx(11)))
seq = [1, 2, 3]
class End:
    def __index__(self):
        seq.clear()
        return 2
print(seq[:End()], seq)
r = range(-(10**40), 10**41, 5)
print(r[10**25], r[10**25:10**25 + 10:3], r[::-1][:3])
print(slice(-3, None, -(10**40)).indices(10**40), slice(None, None, -2).indices(0))
x = [1, 2, 3, 4]
x[::-1] = x
print(x)
del x[-1::-2]
print(x)
try: print(x[::Idx(0)])
except ValueError: print("zero step")
