def wrap(fn):
    def inner(*args):
        return fn(*args) + ['decorated']
    return inner
class First:
    def words(self):
        return ['base']
class Second(First):
    @wrap
    def words(self):
        return super().words() + [__class__.__name__]
    def lookup(self):
        return lambda: __class__
    @classmethod
    def kind(cls):
        return __class__, cls
class Third(Second): pass
print(Third().words(), Third().lookup()() is Second)
print(Third.kind() == (Second, Third))
print(Second.lookup.__code__.co_freevars)
print(Second.lookup.__closure__[0] is Second.kind.__func__.__closure__[0])
class Meta(type):
    def __new__(mcls, name, bases, namespace):
        namespace.pop('__classcell__')
        return super().__new__(mcls, name, bases, namespace)
try:
    class Lost(metaclass=Meta):
        def check(self):
            return __class__
except RuntimeError:
    print('missing class cell')
