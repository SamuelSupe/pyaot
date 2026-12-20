from __future__ import annotations
from functools import singledispatch, singledispatchmethod, partialmethod, cached_property
from abc import ABC
class Countable(ABC):
    __slots__=()
@singledispatch
def describe(x): return 'default'
@describe.register
def _(x: str | bytes): return len(x)
@describe.register(Countable)
def _(x): return x.size
class Item:
    size=8
    @singledispatchmethod
    @classmethod
    def read(cls, x): return 'unknown'
    @read.register
    @classmethod
    def _(cls, x: int): return x * cls.size
    @cached_property
    def name(self): return describe(self)
    def add(self, x, y): return self.size+x+y
    plus3 = partialmethod(add, 3)
item=Item()
print(describe(item), describe(b'xyz'), describe('é'), item.read(3), item.plus3(2))
Countable.register(Item)
print(describe(item),item.name)
item.size=4
print(describe(item),item.name,Item.read(5))

