import annotationlib
from functools import wraps

def decorate(f):
    @wraps(f)
    def wrapper(*a, **kw):
        return f(*a, **kw)
    return wrapper

@decorate
def fetch(x: Later, n: int=3) -> list[Later]:
    return [x] * n
print(fetch.__annotate__ is not None, fetch.__name__)
res = annotationlib.get_annotations(fetch, format=annotationlib.Format.FORWARDREF)
print(type(res['x']).__name__, res['n'] is int)
print(annotationlib.get_annotations(fetch, format=annotationlib.Format.STRING))
try:
    print(fetch.__annotations__)
except NameError: print('deferred')
class Later: pass
print(fetch.__annotations__['x'] is Later)
print(fetch.__annotate__(1)['return'] == list[Later])
try: fetch.__annotate__(4)
except NotImplementedError: print('format')
def plain(): pass
print(plain.__annotate__ is None)
def hook(fmt): print('custom',fmt); return {'x':bool}
plain.__annotate__ = hook
print(plain.__annotations__,plain.__annotations__)
class C:
    count: int
print(C.__annotate__(1),annotationlib.get_annotations(C,format=annotationlib.Format.STRING))
