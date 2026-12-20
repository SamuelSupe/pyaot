import asyncio

async def main():
    q = asyncio.Queue(2)
    seen = []
    async def consume():
        while True:
            try:
                item = await q.get()
            except asyncio.QueueShutDown:
                return seen
            seen.append(item)
            q.task_done()
            await asyncio.sleep(0)
    consumer = asyncio.create_task(consume())
    for i in range(12):
        await q.put(i ** 2)
    await q.join()
    q.shutdown()
    print(q.empty(), q.full(), q.maxsize, await consumer)
    try:
        q.put_nowait(1)
    except asyncio.QueueShutDown as e:
        print(type(e).__name__)
    for cls in (asyncio.Queue, asyncio.LifoQueue, asyncio.PriorityQueue):
        q = cls(3)
        for k in [8, 2, 5]:
            q.put_nowait(k)
        try:
            q.put_nowait(3)
        except asyncio.QueueFull as e:
            print(type(e).__name__)
        print(q.qsize(), [q.get_nowait() for _ in range(3)])
    waiter = asyncio.create_task(q.get())
    await asyncio.sleep(0)
    waiter.cancel()
    try:
        await waiter
    except asyncio.CancelledError:
        print("cancelled")
    await q.put(17)
    print(await q.get())

asyncio.run(main())
