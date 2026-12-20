import asyncio, os, signal
from asyncio import unix_events
from asyncio.subprocess import PIPE

async def probe(index):
    child = await asyncio.create_subprocess_exec(
        "/bin/sh", "-c", 'printf "%s" "$1"; exit "$1"', "sh", str(index),
        stdout=PIPE, stderr=PIPE)
    out, err = await child.communicate()
    return (out, err, child.returncode, await child.wait())

async def main():
    print(await asyncio.gather(*(probe(i) for i in range(6))))
    child = await asyncio.create_subprocess_exec("/bin/cat", stdin=PIPE, stdout=PIPE)
    try:
        child.send_signal(signal.SIGSTOP)
        async with asyncio.timeout(8):
            while not os.waitid(os.P_PID, child.pid, os.WSTOPPED | os.WNOHANG):
                await asyncio.sleep(0.002)
        pending = asyncio.create_task(child.wait())
        await asyncio.sleep(0.01)
        print(child.returncode, pending.done())
        pending.cancel()
        try:
            await pending
        except asyncio.CancelledError:
            print("cancelled wait", child.returncode)
        child.send_signal(signal.SIGCONT)
        child.stdin.write(b"hello\n")
        await child.stdin.drain()
        print(await child.stdout.readline())
    finally:
        if child.returncode is None:
            child.kill()
        print(await child.wait(), await child.wait())
    try:
        os.waitpid(child.pid, os.WNOHANG)
    except ChildProcessError:
        print("reaped")

original = unix_events.can_use_pidfd
try:
    unix_events.can_use_pidfd = lambda: False
    asyncio.run(main())
finally:
    unix_events.can_use_pidfd = original
