import gc, sys

events = []
old = sys.get_asyncgen_hooks()
def first(gen):
    events.append(("first", gen.__name__))

def finish(gen):
    events.append(("finish", gen.__name__))

async def records():
    yield 14
    yield 19

for pair in [(first, "bad"), (None, 3), (4, finish)]:
    try:
        sys.set_asyncgen_hooks(*pair)
    except TypeError as exc:
        print(str(exc), sys.get_asyncgen_hooks() == old)
sys.set_asyncgen_hooks(firstiter=first)
sys.set_asyncgen_hooks(finalizer=finish)
now = sys.get_asyncgen_hooks()
print(now[0] is first, now[1] is finish, now.firstiter is first, now.finalizer is finish)

source = records()
it = source.__anext__()
print(events)
sys.set_asyncgen_hooks(*old)
try:
    it.send(None)
except StopIteration as result:
    print(result.value)
del it
try:
    source.__anext__().send(None)
except StopIteration as result:
    print(result.value)
del source
gc.collect()
print(events, sys.get_asyncgen_hooks() == old)
