import inspect, sys, types
ALPHA = 12
def parent(q):
    def inner(x, /, b=3, *args, option=True, **kwargs):
        z = len(x)
        a = q + ALPHA
        return a + z + obj.not_here + x.real
    return inner
f = parent(5)
code = f.__code__
print(code.co_name, code.co_qualname, code.co_names, code.co_varnames, code.co_freevars)
cv = inspect.getclosurevars(f)
print(cv.nonlocals, cv.globals, sorted(cv.builtins), sorted(cv.unbound))
print(inspect.getargs(code))
print(inspect.getcallargs(f, 'x', 2, 3, key='v'))
print([c.co_name for c in parent.__code__.co_consts if inspect.iscode(c)])
def constants():
    "visible"
    return ('value', 300, False, None)
print(constants.__code__.co_consts)
print(inspect.getmodule(code) is sys.modules[__name__], inspect.getmodule(f).__name__)

