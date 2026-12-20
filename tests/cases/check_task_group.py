import asyncio

async def child(n):
    await asyncio.sleep(0)
    return n*n

async def fail():
    await asyncio.sleep(0)
    raise ValueError("failed")

async def slow():
    try:
        await asyncio.sleep(10)
    finally:
        await asyncio.sleep(0)
        print("clean")

async def main():
    async with asyncio.TaskGroup() as tg:
        tasks = [tg.create_task(child(n)) for n in range(3)]
    print([t.result() for t in tasks])
    try:
        async with asyncio.TaskGroup() as tg:
            tg.create_task(slow())
            tg.create_task(fail())
    except* ValueError as errors:
        print("errors", len(errors.exceptions), errors.exceptions[0])
    tasks = [asyncio.create_task(child(n)) for n in range(3)]
    done, pending = await asyncio.wait(tasks)
    print(sorted(t.result() for t in done), len(pending))
    print(len(asyncio.all_tasks()))

asyncio.run(main())
