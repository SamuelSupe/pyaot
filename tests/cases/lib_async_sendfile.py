import asyncio, io, ssl, tempfile

async def main():
    loop = asyncio.get_running_loop()
    server = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    server.load_cert_chain("certdata/keycert3.pem")
    client = ssl.create_default_context(cafile="certdata/pycacert.pem")
    data = bytes(range(251)) * 719
    received = loop.create_future()

    async def collect(reader, writer):
        received.set_result(await reader.readexactly(100000))
        writer.close()
        await writer.wait_closed()

    listener = await asyncio.start_server(collect, '127.0.0.1', 0, ssl=server)
    async with listener:
        reader, writer = await asyncio.open_connection(*listener.sockets[0].getsockname(),
                                                      ssl=client, server_hostname='localhost')
        with tempfile.TemporaryFile() as source:
            source.write(data)
            source.flush()
            print(await loop.sendfile(writer.transport, source, 9, 90000), source.tell())
        source = io.BytesIO(data)
        print(await loop.sendfile(writer.transport, source, 401, 10000), source.tell())
        print(await asyncio.wait_for(received, 8) == data[9:90009] + data[401:10401])
        writer.close()
        await writer.wait_closed()

asyncio.run(main())
