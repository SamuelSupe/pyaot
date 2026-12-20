trace = []
class Base:
    def __init_subclass__(cls, *, index, **kw):
        trace.append(('base', cls.__name__, index))
        super().__init_subclass__(**kw)
        cls.index = index
class Meta(type):
    @classmethod
    def __prepare__(mcls, name, bases, **kw):
        trace.append(('prepare', name, kw))
        return {'start': 6}
    def __new__(mcls, name, bases, ns, **kwargs):
        trace.append(('new', name, ns['factor']))
        return super().__new__(mcls, name, bases, ns, **kwargs)
    def __init__(cls, name, bases, ns, **kwargs):
        trace.append(('init', name, cls.index))
        super().__init__(name, bases, ns)
    def __call__(cls, *args, **kw):
        trace.append(('call', cls.__name__, args))
        return super().__call__(*args, **kw)
    def identity(cls): return cls.index, cls.__name__
    @property
    def full(cls): return cls.__name__ * 2
    def __getitem__(cls, name):
        return cls.__name__, name
    def __instancecheck__(cls, value): return value == 9
    def __subclasscheck__(cls, x): return x is int
class Field:
    def __set_name__(self, owner, name):
        trace.append(('set_name', owner.__name__, name))
class C(Base, metaclass=Meta, index=3):
    trace.append(('body', start))
    factor = start * 2
    field = Field()
    def __init__(self, x):
        self.value = self.factor * x
class D(C, index=5):
    factor = start + 1
print(type(C).__name__, C.identity(), C.full, D['test'], D(7).value)
print(isinstance(9, C), isinstance(3, D), issubclass(int, C), issubclass(str, D))
print(trace)
class Plain(type): pass
class Other(metaclass=Plain): pass
try:
    class Conflict(Other, C): pass
except TypeError:
    print('conflict')
