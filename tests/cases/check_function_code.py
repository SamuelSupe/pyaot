from types import FunctionType, CellType
def add(x,y=1,*,z=2): return total+x+y+z
a=FunctionType(add.__code__,{'total':10,'__name__':'lib'},'go',(4,),None,{'z':6})
print(a.__name__,a.__qualname__,a.__module__,a(3),a.__code__ is add.__code__)
renamed=add.__code__.replace(co_name='other',co_filename='sample.py',co_firstlineno=7)
print(renamed.co_name,renamed.co_filename,renamed.co_firstlineno)
def create(v):
    def f(x): return v+x
    return f
def other(s):
    def g(x):return s*x
    return g
foo=create(7)
bar=other(100)
original=foo.__code__
foo.__code__=bar.__code__
print(foo(5),foo.__closure__[0].cell_contents,foo.__code__ is bar.__code__)
foo.__code__=original
print(foo(5))
cell=CellType(52)
alias=FunctionType(original,{},closure=(cell,))
print(alias(8))
cell.cell_contents=9
print(alias(3))
try: foo.__code__=add.__code__
except ValueError: print("incompatible")
try: alias.__code__=1
except TypeError: print("invalid")
try: FunctionType(original,{},closure=(1,))
except TypeError: print('bad cell')
