import asyncio, socket

async def main():
    loop = asyncio.get_running_loop()
    with socket.socket(type=socket.SOCK_DGRAM) as source, socket.socket(type=socket.SOCK_DGRAM) as target:
        for sock in (source, target):
            sock.setblocking(False)
            sock.bind(('127.0.0.1', 0))
        reader = loop.create_task(loop.sock_recvfrom(target, 128))
        await asyncio.sleep(0)
        print(await loop.sock_sendto(source, b"hello", target.getsockname()))
        data, remote = await asyncio.wait_for(reader, 3)
        print(data, remote == source.getsockname())
        storage = bytearray(b'.' * 12)
        await loop.sock_sendto(target, b"abcdefg", remote)
        n, addr = await loop.sock_recvfrom_into(source, storage, 4)
        print(n, addr == target.getsockname(), storage)
        try:
            await loop.sock_recvfrom_into(source, storage, 18)
        except ValueError as exc:
            print(type(exc).__name__)

asyncio.run(main())
