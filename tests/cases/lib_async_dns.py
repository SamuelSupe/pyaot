import asyncio, os, socket

async def run():
    loop = asyncio.get_running_loop()
    opts = dict(family=socket.AF_INET, type=socket.SOCK_STREAM, flags=socket.AI_NUMERICHOST)
    flags = socket.NI_NUMERICHOST | socket.NI_NUMERICSERV
    rows = await loop.getaddrinfo('127.0.0.1', 81, **opts)
    print(rows == socket.getaddrinfo('127.0.0.1', 81, **opts),
          type(rows[0][0]).__name__, type(rows[0][1]).__name__)
    print(await loop.getnameinfo(('127.0.0.1', 91), flags))
    before = len(os.listdir('/proc/self/fd'))
    for _ in range(4):
        result = await asyncio.gather(*(loop.getaddrinfo('127.0.0.1', i, **opts) for i in range(24)))
        assert [x[0][-1][1] for x in result] == list(range(24))
        pending = [loop.create_task(loop.getnameinfo(('127.0.0.1', i), flags)) for i in range(24)]
        await asyncio.sleep(0)
        for task in pending:
            task.cancel()
        await asyncio.gather(*pending, return_exceptions=True)
    print("no leak", len(os.listdir('/proc/self/fd')) == before)
    try:
        await loop.getaddrinfo("bad numeric address", 80, **opts)
    except socket.gaierror as exc:
        print(type(exc).__name__, exc.errno == socket.EAI_NONAME)
    print((await loop.getaddrinfo("localhost", 80, family=socket.AF_INET))[0][-1][1])

asyncio.run(run())
