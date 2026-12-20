import gc
import weakref

calls = []
saved = []

class Problem(Exception):
    def __del__(self):
        calls.append((type(self).__name__, self.args))
        if self.args == ('save',):
            saved.append(self)

class Child(Problem):
    pass

class NoWeakRef(Exception):
    __slots__ = ()

def fail():
    try:
        raise Problem('cause')
    except Problem as error:
        raise Child('effect') from error

def run():
    try:
        fail()
    except Child as error:
        assert error.__cause__ is error.__context__
        return weakref.ref(error)

ref = run()
gc.collect()
print(sorted(calls), ref() is None)
calls.clear()
p = Child('save')
ref = weakref.ref(p)
del p
gc.collect()
print(calls, ref() is saved[0], gc.is_finalized(saved[0]))
saved.clear()
gc.collect()
print(calls, ref() is None)
calls.clear()
p = Problem('cycle')
p.loop = p
ref = weakref.ref(p)
del p
gc.collect()
print(calls, ref() is None)

class AddedLater(Exception):
    pass

p = AddedLater('later')
AddedLater.__del__ = Problem.__del__
del p
gc.collect()
print(calls)
try:
    weakref.ref(NoWeakRef())
except TypeError:
    print('no weak references')
