"""Linux descriptor flags, record locks, and supported device requests."""
from posix import _fcntl, _fcntl_constants
from operator import index as _index

globals().update(_fcntl_constants)


def _descriptor(value):
    if not isinstance(value, int):
        try:
            value = value.fileno()
        except AttributeError:
            raise TypeError('argument must be an int, or have a fileno() method.') from None
        if not isinstance(value, int):
            raise TypeError('fileno() returned a non-integer')
    if not -0x80000000 <= value <= 0x7fffffff:
        raise OverflowError('file descriptor out of range')
    if value < 0:
        raise ValueError(f'file descriptor cannot be a negative integer ({value})')
    return value


def _argument(value):
    if isinstance(value, str):
        return value.encode()
    try:
        return _index(value)
    except TypeError:
        pass
    with memoryview(value) as data:
        if not data.c_contiguous:
            raise TypeError('argument must be a contiguous buffer')
        return data.tobytes()


def fcntl(fd, cmd, arg=0, /):
    return _fcntl(_descriptor(fd), 'fcntl', _index(cmd), _argument(arg))


def flock(fd, operation, /):
    _fcntl(_descriptor(fd), 'flock', _index(operation), 0)


def lockf(fd, cmd, len=0, start=0, whence=0, /):
    _fcntl(_descriptor(fd), 'lockf', _index(cmd), (_index(len), _index(start), _index(whence)))


def ioctl(fd, request, arg=0, mutate_flag=True, /):
    fd = _descriptor(fd)
    request = _index(request)
    if isinstance(arg, int):
        return _fcntl(fd, 'ioctl', request, arg)
    if isinstance(arg, str):
        arg = arg.encode()
    with memoryview(arg) as view:
        if not view.c_contiguous:
            raise TypeError('argument must be a contiguous buffer')
        status, result = _fcntl(fd, 'ioctl', request, view.tobytes())
        if view.readonly or not mutate_flag:
            return result
        with view.cast('B') as buf:
            buf[:] = result
        return status
