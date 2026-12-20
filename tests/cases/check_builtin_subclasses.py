import json
class Default(dict):
    def __init__(self, start):
        super().__init__(x=start)
        self.events = []
    def __missing__(self, key):
        self.events.append(key)
        return -1
    def __getitem__(self,key):
        return 2 * super().__getitem__(key)
d = Default(4)
d.update(extra=8)
print(d['x'], d['z'], d.events, d.get('x'), d.get('z'))
print(dict.__getitem__(d,'extra'),len(d),list(d), 'extra' in d)
d['tag'] = False
print(d, json.dumps(d,sort_keys=True),d==dict(x=4,extra=8,tag=False))
class Numbers(list):
    def __init__(self, *values):
        list.__init__(self,values)
    def append(self, item):
        super().append(item * 3)
    def __getitem__(self,k):
        return super().__getitem__(k)
n = Numbers(3,1)
n.append(2)
n.sort()
sibling = n
n += [5]
n[0]=10
del n[-1]
print(n, n[::-1], n is sibling, n+[],isinstance(n,list),tuple(n))
class Empty(set): pass
s = Empty()
print(bool(s),s==set())
s.add(8)
s |= {9}
print(bool(s), sorted(s),isinstance(s,Empty))
class Distance(int):
    def __new__(cls,value):
        return super().__new__(cls, value+1)
    def __add__(self,other):
        return int.__add__(self,other) + 10
    def __str__(self):
        return str(int(self))+'m'
a = Distance(5)
print(a, repr(a), a+3, 3+a, a*5, a.bit_length(), a==6, int(a), [0]*a)
print({a:'hi'}[6],isinstance(a,int))
class Label(str):
    def __new__(cls, s): return str.__new__(cls,s.upper())
    def shout(self): return self + "!"
t = Label('hi')
print(t,t.lower(),t.shout(),len(t),t[0],t=='HI',{'HI':3}[t], type(str(t)) is str)
class Pair(tuple):
    __slots__ = ()
    def __new__(cls, a, b): return tuple.__new__(cls, [a, b])
    @property
    def total(self): return sum(self)
pair = Pair(1,2)
print(pair, pair.total, pair==(1,2),hash(pair)==hash((1,2)), sorted(pair), hasattr(pair,'__dict__'))
match pair:
    case (a,b): print(a,b)
try:
    class Wrong(int,list): pass
except TypeError: print('conflict')
try:
    class Bad(bool): pass
except TypeError: print('invalid')
