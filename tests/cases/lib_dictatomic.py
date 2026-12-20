counts = [0, 0]
class K:
    def __init__(self, label): self.label = label
    def __hash__(self):
        counts[0] += 1
        return 1
    def __eq__(self, other):
        counts[1] += 1
        return self.label == other.label

a, b, c = K("a"), K("a"), K("b")
d = {}
print(d.setdefault(a, 3), d.setdefault(b, 4), d.setdefault(c, 5), counts)
s = {a, c}
counts[:] = [0, 0]
fs = frozenset(s)
print(counts.copy(), fs == s, fs in {fs}, s in {fs})
print(hash(fs) == hash(frozenset(s)))

class Reset:
    def __hash__(self): return 1
    def __eq__(self, other):
        target.clear()
        target[3] = "side"
        return True
target = {Reset(): "old"}
target.update({1: "new"})
print(sorted(target.items()))

