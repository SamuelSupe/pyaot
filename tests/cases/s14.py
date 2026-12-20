import asyncio
class Resource:
    async def __aenter__(self):
        print('entered')
        return self
    async def __aexit__(self, cls, exc, tb):
        print('begin', cls.__name__)
        await asyncio.sleep(0)
        print('end')
async def worker():
    async with Resource():
        print('waiting')
        await asyncio.sleep(10)
        print('unexpected')
async def main():
    task = asyncio.create_task(worker())
    await asyncio.sleep(0)
    print('cancel', task.cancel())
    try:
        await task
    except asyncio.CancelledError:
        print('cancelled', task.cancelled(), task.done())
asyncio.run(main())
