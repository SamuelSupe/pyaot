import socket, select, os, errno
with socket.socketpair()[0] as anon:
    print(anon.family == socket.AF_UNIX, anon.type == socket.SOCK_STREAM)
r, w = socket.socketpair()
with r, w:
    print(r.getblocking(), r.gettimeout())
    print(r.timeout)
    r.setblocking(False)
    print(r.timeout)
    try:
        r.recv(8)
    except BlockingIOError as e:
        print(e.errno == errno.EAGAIN)
    r.settimeout(0.02)
    try:
        r.timeout = None
    except AttributeError:
        print(r.timeout, r.gettimeout())
    try:
        r.recv(1)
    except TimeoutError:
        print("timeout")
    print(w.send(b"abcdef"))
    print(select.select([r],[],[],0)[0] == [r],r.recv(2,socket.MSG_PEEK))
    buf = bytearray(10)
    print(r.recv_into(memoryview(buf)[1:7]), buf)
    other = w.dup()
    w.close()
    other.sendall(b"xy")
    other.shutdown(socket.SHUT_WR)
    print(r.recv(8), r.recv(8))
    other.close()
print(r.fileno(), w.fileno())

