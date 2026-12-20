import os
import time
import select
import struct

fd = os.eventfd(1, os.EFD_NONBLOCK | os.EFD_CLOEXEC)
try:
    os.eventfd_write(fd, 2**63)
    print(os.get_inheritable(fd), select.select([fd], [], [], 0)[0] == [fd])
    print(os.eventfd_read(fd), select.select([fd], [], [], 0)[0])
    try:
        os.eventfd_read(fd)
    except BlockingIOError:
        print('no more events')
finally:
    os.close(fd)
fd = os.timerfd_create(time.CLOCK_MONOTONIC, flags=os.TFD_NONBLOCK)
try:
    print(os.get_inheritable(fd), os.timerfd_gettime_ns(fd))
    print(os.timerfd_settime_ns(fd, initial=1_000_000, interval=0))
    print(select.select([fd], [], [], 3)[0] == [fd])
    print(struct.unpack("=Q", os.read(fd, 8)), os.timerfd_gettime(fd))
    print(os.timerfd_settime(fd, initial=0, interval=0))
finally:
    os.close(fd)
