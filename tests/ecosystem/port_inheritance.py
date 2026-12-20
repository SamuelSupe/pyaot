import attrs
import inspect
import pickle

events = []
@attrs.define(slots=False)
class Root:
    x: int
    def __attrs_pre_init__(self, x, **kwargs):
        events.append(('pre', x, sorted(kwargs.items())))
    def __attrs_post_init__(self):
        events.append(('post', self.x))

@attrs.define(slots=False, kw_only=True)
class Node(Root):
    kind: str = attrs.field(default='leaf', repr=str.upper)

@attrs.define(init=False)
class Manual:
    val: int
    def __init__(self, text):
        self.__attrs_init__(int(text) + 2)

@attrs.define
class Notice(Exception):
    msg: str
    line: int

n = Node(4, kind='branch')
print(n, events, inspect.signature(Node))
print(Manual('5'), attrs.has(Node), attrs.fields_dict(Node)['x'].type)
print(pickle.loads(pickle.dumps(n)) == n)
exc = Notice('bad', 19)
print(str(exc), exc.args, repr(exc))
Foo = attrs.make_class('Foo', {'x':attrs.field(), 'y':attrs.field(default='zz')})
print(Foo(1), Foo(2) == Foo(2))
