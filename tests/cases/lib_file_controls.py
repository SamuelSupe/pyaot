import errno
import fcntl
import os
import tempfile
import termios
import struct

read_fd, write_fd = os.pipe2(os.O_CLOEXEC)
try:
    print(bool(fcntl.fcntl(read_fd, fcntl.F_GETFD) & fcntl.FD_CLOEXEC))
    os.write(write_fd, b"data")
    data = bytearray(4)
    print(fcntl.ioctl(read_fd, termios.FIONREAD, data), struct.unpack("i", data))
    print(struct.unpack("i", fcntl.ioctl(read_fd, termios.FIONREAD, bytes(4))))
    other = fcntl.fcntl(read_fd, fcntl.F_DUPFD_CLOEXEC, 7)
    try:
        print(other >= 7, os.get_inheritable(other), os.read(other, 4))
        flags = fcntl.fcntl(other, fcntl.F_GETFL)
        fcntl.fcntl(other, fcntl.F_SETFL, flags | os.O_NONBLOCK)
        print(os.get_blocking(read_fd))
        try:
            os.read(read_fd, 1)
        except BlockingIOError as e:
            print(e.errno == errno.EAGAIN)
    finally:
        os.close(other)
finally:
    os.close(write_fd)
    os.close(read_fd)
with tempfile.NamedTemporaryFile() as a, open(a.name, "r+b") as b:
    fcntl.flock(a, fcntl.LOCK_EX)
    try:
        fcntl.flock(b, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError as e:
        print(e.errno == errno.EAGAIN)
    fcntl.flock(a, fcntl.LOCK_UN)
    fcntl.flock(b, fcntl.LOCK_EX | fcntl.LOCK_NB)
    fcntl.lockf(b, fcntl.LOCK_EX, 10, 2)
    print(fcntl.lockf(b, fcntl.LOCK_UN, 10, 2))

# Linux descriptor queries take a descriptor number, while write-life
# hints and range clones use fixed-layout byte records.
with tempfile.TemporaryFile() as src, tempfile.TemporaryFile() as dst:
    alias = os.dup(src.fileno())
    try:
        print(fcntl.fcntl(src, fcntl.F_DUPFD_QUERY, alias),
              fcntl.fcntl(src, fcntl.F_DUPFD_QUERY, dst.fileno()))
        print(fcntl.fcntl(alias, fcntl.F_GETLEASE) == fcntl.F_UNLCK,
              fcntl.fcntl(alias, fcntl.F_GETSIG))
        fcntl.ioctl(alias, termios.FIONCLEX)
        print(os.get_inheritable(alias))
        fcntl.ioctl(alias, termios.FIOCLEX)
        print(os.get_inheritable(alias))
        hint = fcntl.fcntl(alias, fcntl.F_GET_RW_HINT, bytes(8))
        print(struct.unpack("=Q", hint)[0] == fcntl.RWH_WRITE_LIFE_NOT_SET)
        src.write(b"cloned")
        src.flush()
        record = struct.pack("=qQQQ", alias, 0, 0, 0)
        try:
            print(fcntl.ioctl(dst, fcntl.FICLONERANGE, record) == record, dst.read())
        except OSError as exc:
            if exc.errno not in (errno.ENOTTY, errno.EOPNOTSUPP, errno.EXDEV):
                raise
            print("range cloning unavailable")
    finally:
        os.close(alias)

master, slave = os.openpty()
try:
    state = fcntl.ioctl(slave, termios.TIOCGETD, bytes(4))
    print(struct.unpack("=i", state)[0] == termios.N_TTY,
          termios.TIOCINQ == termios.FIONREAD, termios.EXTA, termios.EXTB)
finally:
    os.close(master)
    os.close(slave)
