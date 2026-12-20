import asyncio, ssl
server = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
server.load_cert_chain("certdata/keycert3.pem")
server.set_alpn_protocols(["http/1.1"])
client = ssl.create_default_context(cafile="certdata/pycacert.pem")
client.set_alpn_protocols(["http/1.1"])

async def exercise(upgrade):
    completion = asyncio.get_running_loop().create_future()

    async def echo(reader, writer):
        try:
            if upgrade:
                assert await reader.readline() == b'STARTTLS\n'
                writer.write(b'READY\n')
                await writer.drain()
                await writer.start_tls(server, ssl_handshake_timeout=6)
            size = int(await reader.readline())
            data = await reader.readexactly(size)
            writer.write(data[::-1])
            await writer.drain()
            writer.close()
            await writer.wait_closed()
            completion.set_result(len(data))
        except BaseException as exc:
            completion.set_exception(exc)
            writer.close()

    listener = await asyncio.start_server(echo, '127.0.0.1', 0, ssl=None if upgrade else server)
    async with listener:
        opts = {} if upgrade else dict(ssl=client, server_hostname='localhost', ssl_handshake_timeout=6, ssl_shutdown_timeout=4)
        reader, writer = await asyncio.open_connection(*listener.sockets[0].getsockname(), **opts)
        if upgrade:
            writer.write(b'STARTTLS\n')
            await writer.drain()
            assert await reader.readline() == b'READY\n'
            await writer.start_tls(client, server_hostname="localhost", ssl_handshake_timeout=6)
        layer = writer.get_extra_info('ssl_object')
        print(upgrade, layer.selected_alpn_protocol(), writer.get_extra_info("peercert")['subjectAltName'])
        body = bytes(range(256)) * 350
        writer.write(str(len(body)).encode() + b'\n')
        writer.write(body)
        await writer.drain()
        print(await reader.readexactly(len(body)) == body[::-1])
        print(await reader.read(), reader.at_eof())
        writer.close()
        await writer.wait_closed()
        print(await completion)

async def main():
    await asyncio.wait_for(exercise(False), timeout=12)
    await asyncio.wait_for(exercise(True), timeout=12)

asyncio.run(main())
