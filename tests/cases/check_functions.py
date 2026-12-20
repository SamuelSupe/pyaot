from functools import wraps
from types import MethodType, CodeType
def f(a, /, b: int=2, *args, c=3, **kw) -> tuple:
    "the doc"
    return a, b, args, c, kw
f.tag = 'yes'
print(vars(f), f.__defaults__, f.__kwdefaults__, f.__globals__ is globals())
code = f.__code__
print(isinstance(code,CodeType), code.co_name, code.co_firstlineno, code.co_argcount, code.co_posonlyargcount, code.co_kwonlyargcount, code.co_varnames[:5])
f.__defaults__ = (5, 6)
f.__kwdefaults__['c'] = 7
print(f(), f(8,9,10,c=0,a=2))
print(MethodType(f,4)(9),f.__get__(1)(b=8))
@wraps(f)
def wrapper(*xs, **kw):
    return f(*xs, **kw)
print(wrapper.__wrapped__ is f, wrapper.__name__, wrapper.__doc__, wrapper.__annotations__==f.__annotations__, wrapper.tag, wrapper())
del f.__defaults__
try: f()
except TypeError: print('required')
try: f.__kwdefaults__ = []
except TypeError: print('defaults type')
class C:
    def __init__(self, x): self._x = x
    @property
    def x(self): return self._x
    @x.setter
    def x(self,v): self._x = v
    @classmethod
    def sample(cls): return cls.__name__
obj = C(4)
print(C.x.fget(obj),C.x.__get__(obj,C),C.x.__name__)
C.x.__set__(obj,6)
print(C.x.fget(obj),vars(C)['sample'].__func__(C))
