"""Linux readiness interfaces backed by the runtime's managed descriptors."""
import errno
import math
import operator
import os
import _select as _native
from _select import _poll, poll, select

error = OSError
PIPE_BUF = 4096
POLLIN, POLLPRI, POLLOUT, POLLERR, POLLHUP, POLLNVAL = 1, 2, 4, 8, 16, 32
POLLMSG = 0x400
POLLRDNORM, POLLRDBAND, POLLWRNORM, POLLWRBAND, POLLRDHUP = 64, 128, 256, 512, 8192


def _fd(obj):
    if not isinstance(obj, int):
        if not hasattr(obj, "fileno"):
            raise TypeError("argument must be an int, or have a fileno() method.")
        obj = obj.fileno()
        if not isinstance(obj, int):
            raise TypeError("fileno() returned a non-integer")
    if obj < 0:
        raise ValueError(f"file descriptor cannot be a negative integer ({obj})")
    return int(obj)


def _mask(value):
    value = operator.index(value)
    if value < 0:
        raise ValueError('Cannot convert negative int')
    if value > 65535:
        raise OverflowError('event mask out of range')
    return value


class _Poll:
    def __new__(cls):
        raise TypeError("cannot create 'select.poll' instances")

    def register(self, fd, eventmask=POLLIN | POLLPRI | POLLOUT, /):
        self._fds[_fd(fd)] = _mask(eventmask)

    def modify(self, fd, eventmask, /):
        key = _fd(fd)
        mask = _mask(eventmask)
        if key not in self._fds:
            raise OSError(errno.ENOENT, 'No such file or directory')
        self._fds[key] = mask

    def unregister(self, fd, /):
        del self._fds[_fd(fd)]

    def poll(self, timeout=None, /):
        if timeout is None or timeout < 0:
            timeout = -1
        return _poll(self._fds.items(), math.ceil(timeout))


_Poll.__name__ = _Poll.__qualname__ = 'poll'


def _new_poll():
    result = object.__new__(_Poll)
    result._fds = {}
    return result


EPOLLIN, EPOLLPRI, EPOLLOUT = POLLIN, POLLPRI, POLLOUT
EPOLLERR, EPOLLHUP, EPOLLRDHUP = POLLERR, POLLHUP, POLLRDHUP
EPOLLRDNORM, EPOLLRDBAND = POLLRDNORM, POLLRDBAND
EPOLLWRNORM, EPOLLWRBAND = POLLWRNORM, POLLWRBAND
EPOLLMSG = 0x400
EPOLLEXCLUSIVE, EPOLLWAKEUP = 1 << 28, 1 << 29
EPOLLONESHOT, EPOLLET = 1 << 30, 1 << 31
EPOLL_CLOEXEC = os.O_CLOEXEC


class epoll:
    _descriptor = -1

    def __init__(self, sizehint=-1, flags=0):
        hint = operator.index(sizehint)
        if hint > 2147483647 or hint < -2147483648:
            raise OverflowError('Python int too large to convert to C int')
        if hint != -1 and hint < 1:
            raise ValueError('negative sizehint')
        self._descriptor = _native.epoll_create(operator.index(flags))

    @classmethod
    def fromfd(cls, fd, /):
        result = object.__new__(cls)
        result._descriptor = operator.index(fd)
        return result

    @property
    def closed(self):
        return self._descriptor < 0

    def fileno(self):
        if self.closed:
            raise ValueError("I/O operation on closed epoll object")
        return self._descriptor

    def close(self):
        if not self.closed:
            fd, self._descriptor = self._descriptor, -1
            os.close(fd)

    def __del__(self):
        try:
            self.close()
        except OSError:
            pass

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def register(self, fd, eventmask=EPOLLIN | EPOLLPRI | EPOLLOUT, /):
        return _native.epoll_ctl(self.fileno(), 1, _fd(fd), operator.index(eventmask) & 0xffffffff)

    def modify(self, fd, eventmask, /):
        return _native.epoll_ctl(self.fileno(), 3, _fd(fd), operator.index(eventmask) & 0xffffffff)

    def unregister(self, fd, /):
        return _native.epoll_ctl(self.fileno(), 2, _fd(fd), 0)

    def poll(self, timeout=-1, maxevents=-1):
        limit = operator.index(maxevents)
        delay = -1 if timeout is None or timeout < 0 else math.ceil(timeout * 1000)
        return _native.epoll_wait(self.fileno(), delay, 1023 if limit == -1 else limit)


def _select(rlist, wlist, xlist, timeout=None, /):
    if timeout is not None and timeout < 0:
        raise ValueError("timeout must be non-negative")
    masks = {}
    def prepare(seq, mask):
        pairs = []
        for obj in seq:
            fd = _fd(obj)
            if fd >= 1024:
                raise ValueError("filedescriptor out of range in select()")
            pairs.append((fd, obj))
            masks[fd] = masks.get(fd, 0) | mask
        return pairs
    r = prepare(rlist, POLLIN)
    w = prepare(wlist, POLLOUT)
    x = prepare(xlist, POLLPRI)
    events = dict(_poll(masks.items(), -1 if timeout is None else math.ceil(timeout * 1000)))
    if any(value & POLLNVAL for value in events.values()):
        raise OSError(errno.EBADF, "Bad file descriptor")
    return ([obj for fd, obj in r if events.get(fd, 0) & (POLLIN | POLLHUP | POLLERR)],
            [obj for fd, obj in w if events.get(fd, 0) & (POLLOUT | POLLERR)],
            [obj for fd, obj in x if events.get(fd, 0) & POLLPRI])
