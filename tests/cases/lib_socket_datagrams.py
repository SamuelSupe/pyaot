import socket, struct, os, array, errno, sys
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

# Linux reserves one byte for a terminator on filesystem paths. Abstract
# names include the initial NUL and may use all 108 bytes of sun_path.
path = '长' * 35 + 'ab'
with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as sock:
    sock.bind(path)
    try:
        print(sock.getsockname() == path)
    finally:
        os.unlink(path)

abstract = b'\0' + str(os.getpid()).encode().ljust(107, b'z')
with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as sock:
    sock.bind(abstract)
    print(sock.getsockname() == abstract)

# Address conversion precedes the audit event. A hook sees the original
# object, but mutating it cannot redirect an operation already prepared.
events = []
def audit(event, args):
    if event not in ('socket.bind', 'socket.connect', 'socket.sendto', 'socket.sendmsg'):
        return
    events.append(event)
    address = args[1]
    if address == b'forbidden':
        raise PermissionError(errno.EACCES, 'blocked by hook')
    if isinstance(address, bytearray):
        address[-1] = ord('y')

sys.addaudithook(audit)
with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as sock:
    for address in ('长' * 36, b'\0' + b'a' * 108, bytearray(b'a' * 108),
                    memoryview(b'abcdef')[::2]):
        for operation, args in (
            (sock.bind, (address,)), (sock.connect, (address,)),
            (sock.connect_ex, (address,)), (sock.sendto, (b'x', address)),
            (sock.sendmsg, ([b'x'], [], 0, address))
        ):
            try:
                operation(*args)
            except (OSError, BufferError) as exc:
                print(type(exc).__name__, str(exc), getattr(exc, 'errno', None))
            else:
                raise AssertionError('invalid Unix address accepted')
    print(events)
    print(sock.connect_ex(path) == errno.ENOENT)
    try:
        sock.connect_ex(b'forbidden')
    except PermissionError as exc:
        print(exc.errno == errno.EACCES)
    address = bytearray(abstract)
    sock.bind(address)
    print(address != abstract, sock.getsockname() == abstract)

class Port:
    def __index__(self):
        raise OSError(errno.EINTR, 'port conversion')

with socket.socket() as sock:
    try:
        sock.connect_ex(('127.0.0.1', Port()))
    except OSError as exc:
        print(exc.errno == errno.EINTR)
    for invalid in (None, ('127.0.0.1',), ('127.0.0.1\0', 0), ('127.0.0.1', 65536)):
        try:
            sock.connect_ex(invalid)
        except (TypeError, OverflowError) as exc:
            print(type(exc).__name__, str(exc))
    sock.bind((bytearray(b'127.0.0.1'), 0))
    print(sock.getsockname()[0])
with socket.socket(socket.AF_INET6, socket.SOCK_DGRAM) as sock:
    try:
        sock.connect_ex(('::1', 0, 1 << 20))
    except OverflowError as exc:
        print(str(exc))
print(events)
