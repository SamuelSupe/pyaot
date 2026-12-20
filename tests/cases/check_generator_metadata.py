import inspect
import types
def child():
    yield 41
def parent(n):
    value=n+1
    yield from child()
    yield value
def other(n):
    yield -n
stream=parent(7)
before=parent.__code__
print(stream.gi_code is before,inspect.getgeneratorstate(stream),inspect.getgeneratorlocals(stream))
parent.__code__=other.__code__
print(next(stream),inspect.getgeneratorstate(stream),stream.gi_code is before)
print(stream.gi_yieldfrom.gi_code is child.__code__,inspect.getgeneratorlocals(stream)['value'])
print(next(stream),stream.gi_yieldfrom,list(parent(7)))
stream.close()
print(inspect.getgeneratorstate(stream),inspect.getgeneratorlocals(stream),stream.gi_frame)
@types.coroutine
def pause():
    x=yield 123
    return x+2
async def foo():
    return await pause()
c=foo()
print(inspect.getcoroutinestate(c),c.cr_code.co_name)
print(c.send(None),inspect.getcoroutinestate(c),inspect.isawaitable(c.cr_await))
try: c.send(8)
except StopIteration as e: print(e.value,inspect.getcoroutinestate(c))
