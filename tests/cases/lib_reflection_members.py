import inspect
class Parent:
    "doc on parent"
    def f(self):
        "inherited help"
class Child(Parent):
    @property
    def bomb(self): raise ArithmeticError
    def f(self): pass
    @classmethod
    def on_class(cls): return cls
    @staticmethod
    def plain(): pass
print(inspect.getdoc(Child), inspect.getdoc(Child.f))
print([(k,type(v).__name__) for k,v in inspect.getmembers_static(Child()) if k in ('bomb','plain','on_class','f')])
print([(item.name,item.kind,item.defining_class.__name__) for item in inspect.classify_class_attrs(Child) if item.name in ('bomb','plain','on_class','f')])
print(inspect.formatannotation(dict[str,int]), inspect.formatannotation('x'), inspect.formatannotation(int))

import functools, io, re, types, typing

def capture():
    value = 1
    return lambda: value

fn = capture()
cell = fn.__closure__[0]
field = types.CellType.cell_contents
field.__set__(cell, 30)
print(fn(), field.__get__(cell))
field.__delete__(cell)
try:
    field.__get__(cell)
except ValueError:
    print('empty cell')

for cls in (enumerate, functools.partial):
    print(cls[int].__origin__ is cls)
code = fn.__code__
for name in ('co_lines', 'co_positions', 'co_branches', 'replace'):
    method = getattr(types.CodeType, name)
    print(method.__objclass__ is types.CodeType, method.__name__)
    try:
        method.__get__(object(), object)
    except TypeError:
        print('wrong receiver')
print(types.CodeType.replace(code, co_name='renamed').co_name)

pattern = re.compile(r'(?P<first>a)(b)?')
for obj, names in (
    (io.BytesIO(), ('closed',)),
    (io.StringIO('hello\n'), ('encoding', 'errors', 'line_buffering', 'newlines')),
    (functools.partial(pow, 2), ('func', 'args', 'keywords')),
    (pattern, ('pattern', 'flags', 'groups', 'groupindex')),
    (pattern.match('a'), ('re', 'string', 'regs', 'pos', 'endpos', 'lastindex', 'lastgroup')),
    (super(int, 42), ('__self__',)),
    (len, ('__self__',)),
    (str.upper, ('__objclass__',)),
):
    for name in names:
        d = inspect.getattr_static(type(obj), name)
        print(name, type(d).__name__, d.__objclass__.__name__,
              d.__get__(obj, type(obj)) == getattr(obj, name))

T = typing.TypeVar('T', bound=int)
P = typing.ParamSpec('P')
print(typing.ParamSpec.args.__get__(P) == P.args)
print(typing.TypeVar.evaluate_bound.__get__(T)(1), T.evaluate_bound is T.evaluate_bound)
print(P.evaluate_default(1) is typing.NoDefault, P.evaluate_default is P.evaluate_default)
class Format:
    def __index__(self):
        return 4
for arguments in [(), (Format(),), ('bad',), (1 << 80,)]:
    try:
        print(T.evaluate_bound(*arguments))
    except (TypeError, OverflowError) as error:
        print(type(error).__name__)
type Alias = list[int]
print(typing.TypeAliasType.evaluate_value.__get__(Alias)(), Alias.evaluate_value is Alias.evaluate_value)

