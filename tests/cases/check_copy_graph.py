import copy
from dataclasses import dataclass
class Node:
    __slots__ = ("name","edges")
    def __init__(self,label):
        self.name = label
        self.edges = []
    def value(self): return self.name
a = Node('a')
b = Node('b')
a.edges.extend([b,b])
b.edges.append(a)
c = copy.copy(a)
d = copy.deepcopy(a)
print(c is a, c.edges is a.edges)
print(d.edges[0] is b, d.edges[0] is d.edges[1], d.edges[0].edges[0] is d)
m = copy.deepcopy(a.value)
print(m(),m.__self__ is a)
x = []
t = (x,)
x.append(t)
u = copy.deepcopy(t)
print(u is not t, u[0][0] is u)
class Custom:
    def __copy__(self): return 7
    def __deepcopy__(self, memo): return 8
print(copy.copy(Custom()),copy.deepcopy(Custom()))
@dataclass(frozen=True)
class Item:
    name: str
    weight: int
item = Item('a', 2)
print(copy.replace(item,weight=4),item)
try: copy.replace('x',foo=5)
except TypeError: print('unsupported type')
