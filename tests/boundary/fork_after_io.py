"""Fork directly after a resolver completes, then reuse the resolver."""
import asyncio
import os
import socket
import sys


def pending_request():
    # Even a completed request still belongs to the parent until consumed.
    import _net
    import select

    fd = os.open("/dev/zero", os.O_RDONLY)
    try:
        ticket, ready = _net.start_file_read(fd, 0, 1)
        assert select.select([ready], [], [], 5)[0] == [ready]
        try:
            pid = os.fork()
        except BlockingIOError:
            pass
        else:
            if pid == 0:
                os._exit(2)
            os.waitpid(pid, 0)
            raise AssertionError("fork allowed with a pending request")
        assert _net.finish_io(ticket) == b"\x00"
    finally:
        os.close(fd)
    print("pending request preserved")


async def lookup(port):
    return await asyncio.get_running_loop().getnameinfo(
        ("127.0.0.1", port), socket.NI_NUMERICHOST | socket.NI_NUMERICSERV
    )


if "--pending" in sys.argv:
    pending_request()

events = []
os.register_at_fork(before=lambda: events.append("before"),
                    after_in_parent=lambda: events.append("parent"),
                    after_in_child=lambda: events.append("child"))
for index in range(64):
    port = 8000 + index
    assert asyncio.run(lookup(port)) == ("127.0.0.1", str(port))
    events.clear()
    pid = os.fork()
    if pid == 0:
        os._exit(0 if events == ["before", "child"] else 3)
    assert os.waitpid(pid, 0) == (pid, 0)
    assert events == ["before", "parent"]
print("resolver and fork", index + 1)
