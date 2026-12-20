import os, stat, time, threading, pathlib
os.mkdir('pipe')
root = os.open('pipe', os.O_RDONLY | os.O_DIRECTORY)
try:
    os.mkfifo('data', 0o600, dir_fd=root)
    path = pathlib.Path('pipe/data')
    print(path.is_fifo(), stat.S_ISFIFO(os.stat('data', dir_fd=root).st_mode))
    try:
        os.mkfifo(path)
    except FileExistsError as e:
        print(e.errno)
    fd = os.open('data', os.O_RDWR | os.O_NONBLOCK, dir_fd=root)
    try:
        os.write(fd, b"hello")
        print(os.read(fd, 64))
    finally:
        os.close(fd)
    os.unlink('data',dir_fd=root)
finally:
    os.close(root)
os.rmdir('pipe')
clock = time.pthread_getcpuclockid(threading.get_ident())
print(isinstance(clock,int), time.clock_gettime_ns(clock) >= 0)
