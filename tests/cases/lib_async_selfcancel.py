import asyncio
async def cancels():
    task=asyncio.current_task()
    task.cancel("message")
    try: await asyncio.sleep(60)
    except asyncio.CancelledError as e:print(str(e),task.cancelling(),task.uncancel())
    return 5
async def main():
    t=asyncio.create_task(cancels())
    t.details='job'
    print(await t,t.cancelled(),t.details)
    async def cancel_return():
        asyncio.current_task().cancel()
        return 7
    task=asyncio.create_task(cancel_return())
    try: await task
    except asyncio.CancelledError:print(task.done(),task.cancelled())
asyncio.run(main())
