import asyncio
from contextvars import ContextVar,copy_context
value = ContextVar("value", default=0)
async def child(n):
    old = value.get()
    value.set(n)
    await asyncio.sleep(0)
    return old,value.get()
async def main():
    loop=asyncio.get_running_loop()
    seen=[]
    value.set(2)
    context=copy_context()
    value.set(3)
    f=loop.create_future()
    f.add_done_callback(lambda f: seen.append(("done", value.get())))
    handle=loop.call_soon(seen.append, 9)
    handle.cancel()
    timer=loop.call_later(60,seen.append, "late")
    timer.cancel()
    loop.call_soon(lambda:seen.append(("call",value.get())),context=context)
    value.set(4)
    f.set_result(None)
    await asyncio.sleep(0)
    print(seen, handle.cancelled(), timer.cancelled())
    t=asyncio.create_task(child(8), context=context)
    print(await t,t.get_context() is context, value.get(),context.get(value))
    errors=[]
    loop.set_exception_handler(lambda l,ctx: errors.append(type(ctx['exception']).__name__))
    loop.call_soon(lambda:1/0)
    await asyncio.sleep(0)
    print(errors)
    return loop
loop=asyncio.run(main())
print(loop.is_closed(), value.get())
with asyncio.Runner() as runner:
    print(runner.run(child(11)), runner.run(child(12)), value.get())

