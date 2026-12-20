import asyncio

async def main():
    ready = asyncio.Event()
    lock = asyncio.Lock()
    log = []
    async def worker(i):
        await ready.wait()
        async with lock:
            log.append(i)
            await asyncio.sleep(0)
            log.append(-i)
    tasks = [asyncio.create_task(worker(i)) for i in range(1, 4)]
    await asyncio.sleep(0)
    ready.set()
    await asyncio.gather(*tasks)
    print(log, lock.locked(), ready.is_set())
    sem = asyncio.BoundedSemaphore(2)
    print(await sem.acquire(), sem.locked())
    async with sem:
        print(sem.locked())
    sem.release()
    try:
        sem.release()
    except ValueError as e:
        print(type(e).__name__)
    c = asyncio.Condition()
    values = []
    async def producer():
        async with c:
            values.append(123)
            c.notify()
    task = asyncio.create_task(producer())
    async with c:
        print(await c.wait_for(lambda: len(values) > 0), values)
    await task

asyncio.run(main())
