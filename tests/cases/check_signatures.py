import inspect
from functools import partial, wraps
def calc(a: int,b=3,/, c: str='hi', *a2, flag: bool=True, **kw) -> tuple:
    """Hello
        world
    """
    return a,b,c,a2,flag,kw
sig = inspect.signature(calc)
print(sig,repr(sig))
print(inspect.getdoc(calc))
print([(p.name,p.kind.name,p.default is p.empty) for p in sig.parameters.values()])
print(inspect.getfullargspec(calc))
bound = sig.bind(9,4,'yes',0,8,flag=False,extra=7,a=4)
print(bound, bound.args,bound.kwargs,calc(*bound.args,**bound.kwargs))
partial_args = sig.bind_partial(c='ok',name=8)
partial_args.apply_defaults()
print(partial_args.arguments,partial_args.args,partial_args.kwargs)
for fn in (lambda:sig.bind(),lambda:sig.bind(1,2,3,c=3)):
    try: fn()
    except TypeError: print('error')
@wraps(calc)
def wrapper(*args,**kw): return calc(*args,**kw)
print(inspect.unwrap(wrapper) is calc,inspect.signature(wrapper)==sig)
class C:
    def __init__(self, x=4): self.x=x
    def method(self,a,/,b=2,*,opt=None): return self.x+a+b
print(inspect.signature(C),inspect.signature(C().method),inspect.signature(C.method))
print(inspect.signature(partial(calc, 1, c='abc')))
def g(): yield 1
async def co(): pass
async def ag(): yield 2
print(inspect.isfunction(calc),inspect.ismethod(C().method),inspect.isgeneratorfunction(g),inspect.iscoroutinefunction(co),inspect.isasyncgenfunction(ag))
print(str(inspect.signature(C().method).replace(return_annotation=int)))
