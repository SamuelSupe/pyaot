import asyncio
import os

async def wait_data(fd):
    loop = asyncio.get_running_loop()
    result = loop.create_future()
    loop.add_reader(fd, result.set_result, True)
    try:
        await result
    finally:
        print("removed", loop.remove_reader(fd))
        await asyncio.sleep(0)

async def run():
    r, w = os.pipe()
    duplicate = os.dup(r)
    try:
        task = asyncio.create_task(wait_data(r))
        await asyncio.sleep(0)
        print(task.cancel())
        try:
            await task
        except asyncio.CancelledError:
            print("cancelled")
        os.write(w, b"A")
        print(os.read(duplicate, 1))
    finally:
        os.close(duplicate)
        os.close(r)
        try:
            os.write(w, b"X")
        except BrokenPipeError:
            print("broken")
        os.close(w)
    print(len(asyncio.all_tasks()))

asyncio.run(run())
