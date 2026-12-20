import asyncio, contextvars, signal

loop = asyncio.new_event_loop()
tag = contextvars.ContextVar("tag", default="unset")
seen = []

def receive(sig):
    seen.append((sig, tag.get()))
    loop.stop()

async def invalid():
    pass

try:
    for signum, callback in [("TERM", receive), (0, receive),
                             (signal.SIGKILL, receive), (signal.SIGUSR1, invalid)]:
        try:
            loop.add_signal_handler(signum, callback)
        except (ValueError, RuntimeError, TypeError) as exc:
            print(type(exc).__name__)
    tag.set("registration")
    loop.add_signal_handler(signal.SIGALRM, receive, "alarm")
    tag.set("idle")
    signal.setitimer(signal.ITIMER_REAL, 0.02)
    loop.run_forever()
    print(loop.remove_signal_handler(signal.SIGALRM), loop.remove_signal_handler(signal.SIGALRM))
    loop.add_signal_handler(signal.SIGUSR1, receive, "old")
    loop.add_signal_handler(signal.SIGUSR1, receive, "new")
    loop.call_soon(signal.raise_signal, signal.SIGUSR1)
    loop.run_forever()
    print(seen)
finally:
    signal.setitimer(signal.ITIMER_REAL, 0)
    loop.close()
print(signal.getsignal(signal.SIGUSR1) == signal.SIG_DFL)
