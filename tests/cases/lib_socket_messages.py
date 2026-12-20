import socket, os, array, struct, errno

for length in (0, 1, 7, 8, 12, 16, 233):
    print(length, socket.CMSG_LEN(length), socket.CMSG_SPACE(length))
for helper in (socket.CMSG_LEN, socket.CMSG_SPACE):
    for size in (-1, 2**31):
        try:
            helper(size)
        except OverflowError as e:
            print(type(e).__name__)

a,b = socket.socketpair()
with a, b:
    a.settimeout(1.5)
    b.settimeout(1.5)
    print(a.sendmsg((v for v in [b'first', memoryview(b'+second')])))
    left = bytearray(b'--')
    mid = bytearray(b'......')
    right = bytearray(b'????????')
    views = [left, memoryview(mid)[1:5], right]
    print(b.recvmsg_into(iter(views)), left, mid, right)
    for target in ([b'x'], [memoryview(mid)[::2]]):
        try:
            b.recvmsg_into(target)
        except TypeError as e:
            print(type(e).__name__)
    print(a.sendmsg([b'keep', b'going']))
    print(b.recvmsg(4, 0, socket.MSG_PEEK), b.recvmsg(9))
    r, w = os.pipe()
    try:
        print(socket.send_fds(a, (b'ok', b'!'), [w]))
        data, fds, flags, peer = socket.recv_fds(b, 3, 1)
        print(data, len(fds), flags, peer)
        try:
            os.write(fds[0], b'via-rights')
            print(os.read(r, 20))
        finally:
            os.close(fds[0])
        socket.send_fds(a, [b't'], [w, r])
        data, controls, flags, peer = b.recvmsg(2, 0)
        print(data, controls, bool(flags & socket.MSG_CTRUNC), peer)
    finally:
        os.close(r)
        os.close(w)
    b.setblocking(False)
    try:
        b.recvmsg(1)
    except BlockingIOError:
        print('would block')
    b.settimeout(0.01)
    try:
        b.recvmsg(1)
    except TimeoutError:
        print('timeout')
