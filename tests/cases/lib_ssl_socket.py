import socket, ssl
server = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
server.load_cert_chain("certdata/keycert3.pem")
client = ssl.create_default_context(cafile="certdata/pycacert.pem")
x, y = socket.socketpair()
x.setblocking(False)
y.setblocking(False)
a = client.wrap_socket(x, server_hostname='localhost', do_handshake_on_connect=False)
b = server.wrap_socket(y, server_side=True, do_handshake_on_connect=False)
print(x.fileno(), y.fileno(), a.getblocking(), b.getblocking())
with a, b:
    pending = [a, b]
    for turn in range(20):
        for peer in pending[:]:
            try:
                peer.do_handshake()
            except (ssl.SSLWantReadError, ssl.SSLWantWriteError):
                pass
            else:
                pending.remove(peer)
        if not pending:
            break
    print(len(pending), a.version() == b.version(), a.getpeercert()['subjectAltName'])
    a.settimeout(2)
    b.settimeout(2)
    a.sendall(b'line 1\nline 2\n')
    with b.makefile('rb') as f:
        print(f.readline(), f.readline())
    b.sendall(b'reply')
    dst = bytearray(12)
    print(a.recv_into(dst), dst)
    a.settimeout(0.05)
    try:
        a.recv(1)
    except TimeoutError:
        print('timeout')
print(a.fileno(), b.fileno())
