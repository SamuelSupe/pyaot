import inspect, functools, sys, time
from unittest.mock import MagicMock, AsyncMock
log = []
class Hash:
    def __get__(self, instance, owner):
        log.append((type(instance).__name__, owner.__name__))
        return lambda: 43
class X:
    __hash__ = Hash()
class Meta(type):
    __hash__ = Hash()
class Y(metaclass=Meta):
    pass
print(hash(X()), hash(Y), log)
class Static:
    __hash__ = staticmethod(lambda: 73)
print(hash(Static()))
class Block:
    def __sizeof__(self):
        return object.__sizeof__(self) + 33
print(object.__sizeof__(Block()) > 0, sys.getsizeof(Block()) >= object.__sizeof__(Block()) + 33)
class L(list): pass
class T(tuple): pass
class D(dict): pass
class Item:
    def __init__(self, name):
        self.name = name
    def __eq__(self, other):
        print(self.name, other.name)
        return self.name == 'b'
a, b = Item('a'), Item('b')
print([a] == L([b]), (a,) == T((b,)), {'k':a} == D(k=b))
m = MagicMock()
print(hash(m) == object.__hash__(m), m.__sizeof__() > 0)
print(inspect.iscoroutinefunction(m), inspect.iscoroutinefunction(AsyncMock()))
class Factory:
    def __getattr__(self, attr): return functools.partial(lambda v:v, attr)
print(inspect.iscoroutinefunction(Factory()))
class Worker:
    @inspect.markcoroutinefunction
    def callback(self): pass
    async def run(self, value): pass
    work = functools.partialmethod(run, 42)
print(inspect.iscoroutinefunction(Worker().callback), inspect.iscoroutinefunction(Worker.work))
print(inspect.isbuiltin(time.ctime), time.ctime(0))
