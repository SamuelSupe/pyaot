import builtins
class Finished(StopIteration):
    pass
class Reader:
    def __iter__(self): return self
    def __next__(self): raise Finished(7)
print(list(Reader()), next(Reader(), 42))
class StopIteration(Exception): pass
class A(Reader):
    def __next__(self): raise StopIteration(2)
try:
    next(A(), 42)
except StopIteration as e:
    print('specific', e.args)
class Missing(AttributeError): pass
class Lookup:
    def __getattr__(self, name): raise Missing(name)
print(hasattr(Lookup(), 'a'))
class FakeExceptionGroup(Exception): pass
print(hasattr(FakeExceptionGroup(), 'exceptions'))
class Unsupported(Exception): pass
try:
    raise Unsupported(4)
except Exception as e:
    print(type(e).__name__, str(e))
