import asyncio
async def slow():
    try:
        await asyncio.sleep(8)
    finally:
        await asyncio.sleep(0)
        print("clean")
async def main():
    task=asyncio.current_task()
    loop=asyncio.get_running_loop()
    try:
        async with asyncio.timeout(None) as scope:
            print(scope.when(),scope.expired())
            scope.reschedule(loop.time() + 0.02)
            await slow()
    except TimeoutError as e:
        print(type(e.__cause__).__name__, scope.expired(), task.cancelling())
    did=[]
    async def work():
        did.append(1)
    try:
        await asyncio.wait_for(work(), 0)
    except TimeoutError:
        print("zero", did)
    async with asyncio.timeout_at(loop.time()+5):
        print(await asyncio.wait_for(asyncio.sleep(0, result=42), None))
    print(task.cancelling())
asyncio.run(main())
