import asyncio
async def echo(r,w):
    try:
        data=await r.readuntil(b'!')
        w.write(data.upper())
        await w.drain()
    finally:
        w.close()
        await w.wait_closed()
async def main():
    server=await asyncio.start_server(echo, '127.0.0.1',0)
    address=server.sockets[0].getsockname()
    async with server:
        print(server.is_serving())
        r,w=await asyncio.open_connection(*address)
        w.write(b"hello")
        w.write(b"!")
        await w.drain()
        print(await r.readexactly(5))
        try:
            await r.readexactly(2)
        except asyncio.IncompleteReadError as e:
            print(e.partial,e.expected)
        print(r.at_eof(),w.get_extra_info('peername')==address)
        w.close()
        await w.wait_closed()
    print(server.is_serving())
asyncio.run(main())

