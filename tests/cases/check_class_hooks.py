def factory(name, bases, ns, *, flag):
    return [name, ns['data'], flag]
class Result(metaclass=factory, flag=7):
    data = 'ok'
print(Result)
class Base:
    def __init_subclass__(cls, name='default', **kw):
        super().__init_subclass__(**kw)
        cls.item = name
    def __class_getitem__(cls, value):
        return cls.__name__, value
class Replace:
    def __mro_entries__(self, bases):
        print('bases', len(bases), bases[0] is self)
        return (Base,)
proxy = Replace()
class Target(proxy, name='demo'): pass
print(Target.__orig_bases__[0] is proxy, Target.__bases__[0] is Base, Target.item, Target[80])
attrs = {'x':4}
New = type('New',(Target,),attrs,name='dynamic')
attrs['x'] = 9
print(New.x, New.item, New().__class__.__name__)
class Made:
    def __new__(cls, v):
        print('new', cls.__name__)
        return super().__new__(cls)
    def __init__(self, v):
        self.x = v
print(Made(7).x)
try:
    class Bad(unknown=4): pass
except TypeError: print('rejected')
