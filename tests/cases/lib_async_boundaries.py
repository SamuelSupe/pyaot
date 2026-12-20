import asyncio
other=asyncio.new_event_loop()
async def main():
    f=other.create_future()
    try: await f
    except RuntimeError as exc: print(type(exc).__name__)
    try: await asyncio.current_task()
    except RuntimeError as exc: print(type(exc).__name__)
    try: asyncio.current_task().set_result(7)
    except RuntimeError as exc: print(type(exc).__name__)
    f.cancel()
    async def run():
        await asyncio.sleep(0)
        return 5
    t=asyncio.create_task(run())
    try: t.set_exception(ValueError())
    except RuntimeError as exc: print(type(exc).__name__)
    print(await t)
asyncio.run(main())
other.close()
