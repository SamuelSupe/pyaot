import gc, weakref
events = []
class Base:
    def choose(self, n=0):
        events.append(("old", n))
    @staticmethod
    def static(a, b):
        return a - b
    @classmethod
    def cls(cls, n):
        return cls.__name__ * n
    @property
    def maker(self):
        events.append('property')
        return lambda n: n + 10

class Child(Base):
    pass

def replace():
    Base.choose = lambda self, n: events.append(("new", n))
    return 1

def pause(o):
    o.choose((yield "send"))
obj = Child()
proc = pause(obj)
print(next(proc))
obj.choose(replace())
obj.choose(2)
try:
    proc.send(3)
except StopIteration:
    pass
obj.choose = lambda n: events.append(("instance", n))
obj.choose(4)
print(obj.maker(2), obj.static(6, 1), obj.cls(2))
class Custom(Base):
    def __getattribute__(self, name):
        if name == 'choose':
            events.append('lookup')
            return lambda: 9
        return super().__getattribute__(name)
print(Custom().choose(), events)

refs = []
def instance():
    tmp = Child()
    refs.append(weakref.ref(tmp))
    return tmp
try:
    instance().choose(1 // 0)
except ZeroDivisionError:
    pass
gc.collect()
print(refs[0]() is None)
