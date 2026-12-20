import asyncio,os,tempfile
async def line(r,w):
    try:
        async for data in r:
            w.write(data[::-1])
            await w.drain()
    finally:
        w.close()
        await w.wait_closed()
async def main():
    with tempfile.TemporaryDirectory() as dirname:
        p = os.path.join(dirname,"stream.sock")
        server=await asyncio.start_unix_server(line,p)
        async with server:
            r,w=await asyncio.open_unix_connection(p)
            print(os.path.exists(p),w.can_write_eof())
            w.writelines([b"a\n",b"bc\n"])
            w.write_eof()
            print(await r.read())
            w.close()
            await w.wait_closed()
        print(os.path.exists(p))
asyncio.run(main())
