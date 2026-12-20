import types
@types.coroutine
def pause():
    return (yield 17)
async def gen():
    yield await pause()
g=gen()
x=anext(g)
print(next(x),g.ag_running)
for op in [anext(g),g.aclose(),g.athrow(KeyError)]:
    try: next(op)
    except RuntimeError as exc: print(str(exc))
try: x.send(45)
except StopIteration as exc: print(exc.value,g.ag_running)
try: next(g.aclose())
except StopIteration: print("closed")

