"""Linux selector integration for blocking operations on native values."""
import _net
from _socket import _resolved, _addr_args


async def _wait(loop, query):
    ticket, fd = query
    try:
        done = loop.create_future()

        def ready():
            if not done.done():
                done.set_result(None)

        # This is a private selector notification, independent of any
        # application overrides used to instrument socket registration.
        from asyncio.selector_events import BaseSelectorEventLoop
        BaseSelectorEventLoop._add_reader(loop, fd, ready)
        try:
            await done
        finally:
            BaseSelectorEventLoop._remove_reader(loop, fd)
        return _net.finish_io(ticket)
    finally:
        _net.cancel_io(ticket)


async def _async_getaddrinfo(loop, host, port, family, type, proto, flags):
    from socket import _intenum_converter, AddressFamily, SocketKind
    args = _addr_args(host, port, family, type, proto, flags)
    rows = _resolved(await _wait(loop, _net.start_addrinfo(*args)))
    return [(_intenum_converter(fam, AddressFamily), _intenum_converter(kind, SocketKind),
             protocol, name, addr) for fam, kind, protocol, name, addr in rows]


async def _async_getnameinfo(loop, sockaddr, flags):
    return _resolved(await _wait(loop, _net.start_nameinfo(sockaddr, flags)))


async def readinto(loop, file, view):
    # Pread keeps a cancelled worker from advancing the user's file offset.
    # Only the event loop thread may write through a Python memoryview.
    offset = file.tell()
    data = await _wait(loop, _net.start_file_read(file.fileno(), offset, len(view)))
    if data:
        view[:len(data)] = data
        file.seek(offset + len(data))
    return len(data)
