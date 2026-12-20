import anyio, sniffio
async def worker(send, n):
    async with send:
        await anyio.sleep(0)
        await send.send(n*n)

async def main():
    print(sniffio.current_async_library())
    a,b = anyio.create_memory_object_stream(3)
    async with anyio.create_task_group() as group:
        async with a:
            for i in range(5):
                group.start_soon(worker, a.clone(), i)
        async with b:
            print(sorted([v async for v in b]))
    with anyio.move_on_after(0.003) as scope:
        await anyio.sleep(1)
    print(scope.cancel_called, scope.cancelled_caught)
anyio.run(main)

