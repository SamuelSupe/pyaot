import gc
class K:
    def __init__(self, uid):
        self.uid = uid
    def __hash__(self):
        return 11
    def __eq__(self, other):
        if d:
            d.clear()
            gc.collect()
        return self.uid == other.uid

first = K('a')
d = {first: 'item'}
print(d.get(K('a'), 'missing'), len(d))
d[first] = 1
d[K('b')] = 2
print(list(d.values()))

class Link:
    def __init__(self, index):
        self.index = index
        self.next = self
    def __repr__(self):
        gc.collect()
        return "node" + str(self.index)
a = [Link(i) for i in range(3)]
a.append(a)
print(a)
del a
gc.collect()
print("end")
