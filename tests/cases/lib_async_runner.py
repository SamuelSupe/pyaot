import asyncio
from contextvars import ContextVar
mark = ContextVar("mark",default=0)
seen = []
async def worker(event):
    seen.append(("start",mark.get()))
    try:
        await event.wait()
        seen.append(("resume",mark.get()))
        await asyncio.sleep(999)
    finally:
        await asyncio.sleep(0)
        seen.append("cleaned")
async def start():
    mark.set(42)
    event=asyncio.Event()
    return asyncio.create_task(worker(event)),event
async def resume(t,event):
    print(t.done(), mark.get(), seen)
    mark.set(65)
    event.set()
    await asyncio.sleep(0)
    print(t in asyncio.all_tasks(), seen)
with asyncio.Runner() as runner:
    loop=runner.get_loop()
    print(asyncio.get_event_loop() is loop)
    t,event=runner.run(start())
    runner.run(resume(t,event))
    print(t.cancelled(),loop.is_running(),seen)
print(t.cancelled(), loop.is_closed(), seen,mark.get())
try:
    runner.run(1)
except RuntimeError as exc:
    print(type(exc).__name__)
