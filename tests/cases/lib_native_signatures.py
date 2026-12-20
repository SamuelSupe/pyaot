import inspect, functools, dataclasses
class A:
    def __init__(self, x, y=3, *, z=5): pass
@dataclasses.dataclass
class Point:
    x: int
    y: int = 1
def decorated(f):
    @functools.wraps(f)
    def wrapper(*args, **kwargs) -> int:
        return f(*args, **kwargs)
    return wrapper
print(inspect.signature(A), inspect.signature(Point), inspect.signature(Point.__init__))
for f in (str.join, ' '.join, dict.fromkeys, int.__pow__, classmethod, list.append, object.__new__, len):
    print(inspect.signature(f))
print(inspect.signature(decorated(lambda a: a), follow_wrapped=False))
class Parent(dict):
    x = 4
    @property
    def __dict__(self):
        raise RuntimeError
obj = Parent()
obj.x = 5
print(inspect.getattr_static(obj, 'x'))
