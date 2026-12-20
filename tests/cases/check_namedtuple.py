from collections import namedtuple, defaultdict, ChainMap, Counter, OrderedDict
import copy
Point = namedtuple("Point", "x, y", defaults=[7])
p = Point(3)
print(p, p.x, p.y, Point._fields, Point._field_defaults)
print(p._asdict(), Point._make([4,5]), p._replace(y=2), copy.replace(p,x=8))
print(tuple(p), p == (3,7), isinstance(p,tuple), hasattr(p,'__dict__'))
match p:
    case Point(a, y=b): print(a,b)
R = namedtuple("R", ['foo','class','foo','_z'],rename=True)
print(R._fields,R(1,2,3,4))
for fn in (lambda: Point(1,x=3),lambda: p._replace(z=4), lambda: Point._make([1])):
    try: fn()
    except TypeError: print('bad')
m = ChainMap({'x':2},{'x':4,'z':3})
print(m, dict(m), list(m), dict(m.new_child(x=1,y=8)))
m['w'] = 5
print(m.parents, m.get('z'), 'q' in m)
c = Counter('aab')
old = c
c += Counter(b=4,c=-3)
print(c, c is old, c == Counter(a=2,b=5,c=0), -Counter(a=-2,b=3))
d = defaultdict(list)
d['name'].append('hi')
print(isinstance(d,dict), d, d.copy()==d)
o = OrderedDict(a=2,b=3)
o.move_to_end('b',False)
print(o, o==OrderedDict(a=2,b=3),o.popitem(False))
