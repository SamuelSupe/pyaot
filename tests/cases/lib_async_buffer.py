import asyncio
async def echo(r,w):
    try:
        d=await r.readexactly(524288)
        w.write(d)
        await w.drain()
    finally:
        w.close()
        await w.wait_closed()
async def main():
    server = await asyncio.start_server(echo,"127.0.0.1",0)
    async with server:
        reader,writer=await asyncio.open_connection(*server.sockets[0].getsockname(),limit=4096)
        data=bytes(range(256))*2048
        writer.write(data)
        await writer.drain()
        result=await reader.read()
        print(len(result),result==data)
        writer.close()
        await writer.wait_closed()
asyncio.run(main())
