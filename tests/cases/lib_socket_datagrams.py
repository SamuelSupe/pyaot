import socket, struct, os, array
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as tx, socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as rx:
    rx.bind(('127.0.0.1', 0))
    rx.settimeout(2)
    tx.bind(('127.0.0.1', 0))
    tx.sendmsg([b'12345', b'6789'], (), 0, rx.getsockname())
    first = bytearray(b'aaaaaa')
    n, c, f, peer = rx.recvmsg_into([memoryview(first)[:5]])
    print(n, c, bool(f & socket.MSG_TRUNC), peer == tx.getsockname(), first)
    tx.sendmsg([b'123', b'45678'], [], 0, rx.getsockname())
    n, c, f, peer = rx.recvmsg_into([bytearray(2)], 0, socket.MSG_TRUNC)
    print(n, c, bool(f & socket.MSG_TRUNC), peer == tx.getsockname())

a,b = socket.socketpair(socket.AF_UNIX, socket.SOCK_DGRAM)
with a, b:
    b.settimeout(1)
    b.setsockopt(socket.SOL_SOCKET, socket.SO_PASSCRED, 1)
    a.sendmsg([b'X'])
    msg, anc, flags, addr = b.recvmsg(2, socket.CMSG_SPACE(12))
    level, kind, raw = anc[0]
    pid, uid, gid = struct.unpack('iII', raw)
    print(msg, len(anc), level == socket.SOL_SOCKET, kind == socket.SCM_CREDENTIALS,
          (pid, uid, gid) == (os.getpid(), os.getuid(), os.getgid()))
