import asyncio, socket
async def main():
    r,w=socket.socketpair()
    loop=asyncio.get_running_loop()
    with r,w:
        r.setblocking(False)
        w.setblocking(False)
        task=asyncio.create_task(loop.sock_recv(r,10))
        await asyncio.sleep(0)
        print(task.cancel())
        try: await task
        except asyncio.CancelledError: print("cancelled")
        print(loop.remove_reader(r))
        await loop.sock_sendall(w, b"abc")
        data=bytearray(4)
        print(await loop.sock_recv_into(r,data),bytes(data))
        w.shutdown(socket.SHUT_WR)
        print(await loop.sock_recv(r,2))
asyncio.run(main())
