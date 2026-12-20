import inspect, types, io
from _queue import SimpleQueue, Empty
for m in (object.__str__, object().__str__, str.join, "".join, dict.__dict__["fromkeys"], dict.fromkeys, types.FunctionType.__code__, types.FunctionType.__globals__):
    print(type(m).__name__)
print(list(inspect.signature(object.__init__.__get__).parameters))
print(str.join.__get__("-")(["a", "b"]))
try: str.join.__get__([])
except Exception as e: print(type(e).__name__)
q = SimpleQueue()
push = SimpleQueue.put.__get__(q)
push("abc")
push(item=42, block=False, timeout=-1)
print(q.empty(), q.qsize(), q.get_nowait(), q.get(timeout=0), q.empty())
for kwargs in ({"block": False}, {"timeout": 0.0001}, {"timeout": -1}):
    try: q.get(**kwargs)
    except Exception as e: print(type(e).__name__)

