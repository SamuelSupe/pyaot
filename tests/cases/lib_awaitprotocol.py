async def numbers():
    x = yield 5
    yield x
def drive(awaitable):
    itr=awaitable.__await__()
    try: next(itr)
    except StopIteration as e: print(type(itr).__name__,e.value)
    except StopAsyncIteration: print("done")
    try: next(itr)
    except RuntimeError as e: print(str(e))
g = numbers()
g.__name__='stream'
print(g.__name__,aiter(g) is g)
drive(anext(g))
drive(g.asend(8))
drive(anext(g, 17))
drive(g.aclose())
async def get():return 9
drive(get())

