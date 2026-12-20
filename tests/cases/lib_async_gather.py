import asyncio
async def value(x):
    await asyncio.sleep(0)
    if x<0: raise ValueError('negative')
    return x
async def main():
    a=value(3)
    f=asyncio.gather(a,value(-1),a,return_exceptions=True)
    print(asyncio.isfuture(f), f.done(), f.get_loop() is asyncio.get_running_loop())
    print(await f,f.result(),f.done(),f.exception(),f.cancel())
    print(asyncio.gather().result())
    done=asyncio.get_running_loop().create_future()
    done.set_result(10)
    print(asyncio.gather(done,done).result())
    late=asyncio.create_task(asyncio.sleep(20))
    group=asyncio.gather(late,asyncio.sleep(20),return_exceptions=True)
    await asyncio.sleep(0)
    print(group.cancel('halt'),group.done())
    try:
        await group
    except asyncio.CancelledError as e:
        print(type(e).__name__,e.args,group.cancelled(),late.cancelled(),type(group.exception()).__name__)
    f=asyncio.gather(value(-4),value(8))
    try: await f
    except ValueError as exc: print(exc,f.done(),f.cancel())
asyncio.run(main())
