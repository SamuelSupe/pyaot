import asyncio
async def main():
    pipe=asyncio.subprocess.PIPE
    p=await asyncio.create_subprocess_exec("/bin/cat",stdin=pipe,stdout=pipe)
    p.stdin.write(b"test\n")
    await p.stdin.drain()
    print(await p.stdout.readline())
    task=asyncio.create_task(p.wait())
    await asyncio.sleep(0)
    task.cancel()
    try:await task
    except asyncio.CancelledError:print("cancelled")
    print(p.returncode)
    p.terminate()
    print(await p.wait(), await p.wait())
    print(await p.stdout.read())
asyncio.run(main())
