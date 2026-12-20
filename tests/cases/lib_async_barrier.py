import asyncio
async def main():
    gate=asyncio.Barrier(3)
    async def enter(n):
        i=await gate.wait()
        return n,i
    print(await asyncio.gather(*(enter(i) for i in range(3))))
    print(gate.n_waiting, gate.broken)
    await gate.abort()
    try:
        await gate.wait()
    except asyncio.BrokenBarrierError:
        print("broken")
    await gate.reset()
    print(gate.broken)
    ready=asyncio.Event()
    async def late():
        await ready.wait()
        return 9
    t=asyncio.create_task(late())
    s=asyncio.create_task(asyncio.sleep(0, result=5))
    async for task in asyncio.as_completed([s,t]):
        print(task is s, await task)
        ready.set()
    print([await f for f in asyncio.as_completed([asyncio.sleep(0, result="DONE")])])
asyncio.run(main())

