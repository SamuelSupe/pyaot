import asyncio
import os

async def main():
    r, w = os.pipe()
    loop = asyncio.get_running_loop()
    try:
        os.set_blocking(r, False)
        print(os.get_blocking(r), os.get_blocking(w))
        try:
            os.read(r, 10)
        except BlockingIOError as e:
            print("empty", e.errno)
        future = loop.create_future()
        def read(fd):
            print("readable", loop.remove_reader(fd))
            future.set_result(os.read(fd, 100))
        def send(fd, data):
            print("writable", loop.remove_writer(fd))
            os.write(fd, data)
        loop.add_reader(r, read, r)
        loop.add_writer(w, send, w, b"ready")
        print(await asyncio.wait_for(future, 1.5))
        print(loop.remove_reader(r), loop.remove_writer(w))
        f = loop.create_future()
        def receive():
            loop.remove_reader(r)
            f.set_result(os.read(r, 6))
        loop.add_reader(r, receive)
        loop.call_later(0.003, os.write, w, b"delayed")
        print(await f)
        print(os.read(r, 1))
    finally:
        os.close(r)
        os.close(w)
    try:
        os.read(r, 4)
    except OSError as e:
        print("closed", e.errno)

asyncio.run(main())
