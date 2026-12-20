import os
import tempfile
from array import array

with tempfile.TemporaryFile() as stream:
    fd = stream.fileno()
    print(os.writev(fd, [b'abc', bytearray(b'def'), memoryview(b'g')]))
    print(os.pwritev(fd, [b'AB', b'CD'], 1), os.lseek(fd, 0, os.SEEK_CUR))
    buf = bytearray(b'--------')
    print(os.preadv(fd, [memoryview(buf)[:3], memoryview(buf)[3:]], 0), buf)
    os.lseek(fd, 0, os.SEEK_SET)
    data = bytearray(b'....')
    print(os.readv(fd, [memoryview(data)[:3], memoryview(data)[1:4]]), data)
    tail = array('B', [0, 1, 2])
    print(os.readv(fd, [bytearray(0), tail]), tail.tolist())
    print(os.writev(fd, []), os.readv(fd, []))
    os.lseek(fd, 0, os.SEEK_SET)
    try:
        os.readv(fd, [data, b''])
    except (TypeError, BufferError) as exc:
        print(type(exc).__name__, os.lseek(fd, 0, os.SEEK_CUR))
    scratch = os.dup(fd)
    try:
        os.dup2(fd, scratch, inheritable=False)
        print(os.get_inheritable(scratch), os.read(scratch, 2), os.read(fd, 2))
    finally:
        os.close(scratch)
    os.truncate(fd, 4)
    print(os.pread(fd, 10, 0))
