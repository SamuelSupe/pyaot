from functools import partial, partialmethod, Placeholder as _, singledispatch, singledispatchmethod
def pack(*args, **kwargs): return args, kwargs
p = partial(pack,_,1,_,2,name='alice')
q = partial(p,9,_,7)
print(p(3,4,5), q(8), q.func is pack, q.args)
p.keywords['name'] = 'bob'
print(p(1,2),isinstance(p,partial))
for make in [lambda: p(1),lambda: partial(pack,_),lambda: partial(pack,x=_)]:
    try: make()
    except TypeError: print('bad partial')
class C:
    def add(self,a,b): return a+b
    inc = partialmethod(add,1)
    prepend = partial(pack,9)
print(C().inc(7), C.inc(C(),4))
obj=C()
print(obj.prepend(3)[0][1] is obj)
@singledispatch
def fmt(x): return 'default'
@fmt.register(int)
def number(x): return 'number'
@fmt.register
def text(x:str): return 'text'
@fmt.register(tuple | list)
def seq(x): return 'container'
print([fmt(x) for x in (True,'s',(),[1],1.2)],fmt.dispatch(bool) is number)
class Writer:
    @singledispatchmethod
    def render(self,x): return 'default'
    @render.register(int)
    def integer(self,x): return x+2
print(Writer().render(3),Writer().render('s'))
