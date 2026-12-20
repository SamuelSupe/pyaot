from collections import defaultdict, deque, namedtuple
import pickle
Point = namedtuple('Point', 'x y', defaults=(4,))
print(Point.__doc__, Point.x.__doc__, Point.__new__.__defaults__, Point.__new__.__builtins__)
print(Point[int, int](8), Point(4)._asdict())
d = deque([1, 2, 3], maxlen=4)
print(list(type(reversed(d))(d)))
r = iter(d)
print(next(r))
for protocol in (0, 2, 5):
    clone, iterator = pickle.loads(pickle.dumps((d, r), protocol))
    clone[0] = 8
    print(list(iterator), clone.maxlen)
d.append(d)
print(repr(d))
copy = pickle.loads(pickle.dumps(d))
print(copy[-1] is copy)
def factory():
    index['x'] = 9
    return 7
index = defaultdict(factory)
print(index['x'], dict(index | {'a':1}), dict({'a':1} | index))
del index.default_factory
print(index.default_factory)
