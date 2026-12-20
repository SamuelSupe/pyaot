import asyncio

async def sequence():
    try:
        for x in range(3):
            await asyncio.sleep(0)
            yield x * x
    finally:
        await asyncio.sleep(0)
        print('stream closed')

async def delay(x):
    await asyncio.sleep(0)
    return x * x

async def main():
    print(await asyncio.gather(delay(3), delay(4)))
    print([x async for x in sequence()])
    s = sequence()
    print(await anext(s))
    await s.aclose()
    task = asyncio.create_task(delay(5), name="square")
    print(task.get_name(), await task, task.done(), task.result())
    f = asyncio.get_running_loop().create_future()
    asyncio.get_running_loop().call_soon(f.set_result, 'ok')
    print(await f, f.exception())
    try:
        await asyncio.wait_for(asyncio.sleep(2), 0.002)
    except TimeoutError:
        print('timeout')
    print(len(asyncio.all_tasks()))

asyncio.run(main())
