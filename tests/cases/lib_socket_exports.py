import socket, _socket
for cls in [_socket.socket, socket.socket]:
    try:
        cls.testattr = 1
        print(cls.testattr)
        del cls.testattr
    except TypeError:
        print("immutable")
class Source:
    def __buffer__(self, flags):
        outgoing.clear()
        return memoryview(b"abc")
class Destination:
    def __buffer__(self, flags):
        incoming.clear()
        return memoryview(a)
outgoing = [Source(), b"def"]
a, b = bytearray(3), bytearray(3)
incoming = [Destination(), b]
x, y = socket.socketpair()
with x, y:
    x.settimeout(2)
    y.settimeout(2)
    print(x.sendmsg(outgoing), outgoing)
    print(y.recvmsg_into(incoming), incoming, a, b)
    a.extend(b"X")
    b.extend(b"Y")
    print(a, b)
