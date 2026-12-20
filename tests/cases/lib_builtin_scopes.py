import sys, types

def includes(seq):
    yield len(seq)
    yield sys._getframe().f_builtins is table
    yield len(seq)

table = {'len': lambda q: 100 + len(q)}
glob = {'sys': sys, '__builtins__': table, 'table': table}
clone = types.FunctionType(includes.__code__, glob)
glob['__builtins__'] = {}
it = clone("xyz")
print(clone.__builtins__ is table, it.gi_frame.f_builtins is table, next(it), next(it))
table['len'] = lambda q: -1
print(next(it))

def size(q):
    return len(q)
copy = types.FunctionType(size.__code__, {'__builtins__': {}})
try:
    copy([1])
except NameError as e:
    print(type(e).__name__)
def needs_import():
    import math
    return math.pi
try:
    types.FunctionType(needs_import.__code__, {'__builtins__': {}})()
except ImportError as e:
    print(type(e).__name__)
