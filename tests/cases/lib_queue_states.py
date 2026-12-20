from queue import Queue, LifoQueue, PriorityQueue, Empty, Full, ShutDown, SimpleQueue
import gc
import weakref

def result(f):
    try:
        return f()
    except (ValueError, Empty, Full, ShutDown) as e:
        return type(e).__name__

for cls in (Queue, LifoQueue, PriorityQueue):
    q = cls(3)
    for x in (2, 1, 3):
        q.put_nowait(x)
    print(q.qsize(), q.full(), result(lambda: q.put_nowait(4)))
    q.shutdown()
    print([q.get_nowait() for _ in range(3)], q.empty())
    for _ in range(3):
        q.task_done()
    q.join()
    print(result(q.get_nowait), result(lambda: q.put_nowait(1)), result(q.task_done))
    q = cls()
    q.put("x")
    q.shutdown(immediate=True)
    q.join()
    print(q.empty(), result(q.get_nowait))

class Item:
    pass
q = SimpleQueue()
a = Item()
r = weakref.ref(a)
q.put(a)
del a
gc.collect()
print(q.qsize(), bool(r()), q.get_nowait() is r())
gc.collect()
print(q.empty(), r(), result(q.get_nowait), result(lambda: q.get(timeout=-1)))
