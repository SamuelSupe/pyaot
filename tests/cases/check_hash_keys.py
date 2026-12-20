for x in (0.0, -0.0, -1, 0.5, -0.125, 1e-30, 1e-5, 1.2, 5e-324, 1e30,
          float('inf'), float('-inf'), 1+2j, complex(0.2,-2.3), -(10**75)):
    print(hash(x))

class Token:
    def __init__(self, item):
        self.item = item
    def __hash__(self):
        return hash(self.item)
    def __eq__(self, other):
        return self.item == (other.item if isinstance(other, Token) else other)

for n in (1, -1, -0.5, 2**84, "abc", b'abc'):
    a, b = Token(n), Token(n)
    d = {a: "first", n: "second", b: "third"}
    e = {(n,): "one", (a,): "two"}
    print(len(d), d[a], d[n], d[b], len(e), e[(b,)], len({n, a, b}))
    del d[n]
    print(len(d))
class Huge:
    def __hash__(self): return -(10**99)
print(hash(Huge()) == hash(-(10**99)))
class Bad:
    def __hash__(self): return 'no'
try:
    hash(Bad())
except TypeError as e:
    print(type(e).__name__)
