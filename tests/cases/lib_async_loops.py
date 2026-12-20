import asyncio
import gc
def cycle():
    first = asyncio.new_event_loop()
    second = asyncio.new_event_loop()
    asyncio.set_event_loop(first)
    seen = []
    async def worker(loop, gate):
        seen.append(("run", asyncio.get_running_loop() is loop))
        value = await gate
        seen.append(("done", value))
        return value
    gate = asyncio.Future()
    main = first.create_task(worker(first,gate))
    other = second.create_future()
    background = second.create_task(worker(second,other))
    print(main.get_loop() is first, len(asyncio.all_tasks(first)), asyncio.current_task(second))
    ignored = first.call_soon(seen.append, 'cancelled')
    ignored.cancel()
    first.call_soon(first.stop)
    first.run_forever()
    print(seen,main.done(),background.done(),first.is_running())
    gc.collect()
    other.set_result(11)
    print(second.run_until_complete(background), seen)
    try:
        second.run_until_complete(main)
    except ValueError as exc:
        print(type(exc).__name__)
    gate.set_result(7)
    print(first.run_until_complete(main), seen)
    first.call_soon(lambda: first.call_soon(seen.append,'later'))
    first.stop()
    first.run_forever()
    print(seen)
    first.call_soon(first.stop)
    first.run_forever()
    print(seen)
    first.close()
    second.close()
    asyncio.set_event_loop(None)
    print(first.is_closed(),second.is_closed())
cycle()
