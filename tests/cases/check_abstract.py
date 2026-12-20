from abc import ABC, abstractmethod, ABCMeta, update_abstractmethods
class Source(ABC):
    @property
    @abstractmethod
    def value(self): pass
    @classmethod
    @abstractmethod
    def build(cls): pass
class Child(Source):
    value = 42
print(isinstance(Child,ABCMeta), sorted(Child.__abstractmethods__))
for item in (Source, Child):
    try: item()
    except TypeError: print('abstract',item.__name__)
Child.build = classmethod(lambda cls: cls())
print(update_abstractmethods(Child).build().value)
class B(metaclass=ABCMeta):
    @abstractmethod
    def f(self): pass
class C(B):
    def f(self): return 'ok'
print(C().f())
