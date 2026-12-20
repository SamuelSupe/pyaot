import asyncio
async def main():
    loop=asyncio.get_running_loop()
    seen=[]
    async def work(n):
        seen.append(('begin',n))
        await asyncio.sleep(0)
        seen.append(('end',n))
        return n
    loop.call_soon(seen.append, 'a')
    task = asyncio.create_task(work(1))
    loop.call_soon(seen.append, 'b')
    await asyncio.sleep(0)
    print(seen)
    print(await task,seen)
    async def trivial():
        return "eager"
    done=asyncio.create_task(trivial(),eager_start=True)
    print(done.done(),done.result())
    tasks=[asyncio.create_task(work(i)) for i in range(2,5)]
    done,pending=await asyncio.wait(tasks,return_when=asyncio.FIRST_COMPLETED)
    print(sorted(task.result() for task in done),len(pending))
asyncio.run(main())

