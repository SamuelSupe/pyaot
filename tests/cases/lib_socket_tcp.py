import socket, os
with socket.create_server(('127.0.0.1',0)) as server:
    print(isinstance(server.family, socket.AddressFamily), server.type == socket.SOCK_STREAM)
    server.settimeout(2)
    dest=server.getsockname()
    with socket.create_connection(dest, timeout=2) as client:
        stream, addr = server.accept()
        with stream:
            print(stream.getpeername() == addr, client.getpeername()==dest)
            client.sendall(b"first line\r\nsecond\n")
            client.shutdown(socket.SHUT_WR)
            with stream.makefile("r", encoding="utf-8") as f:
                print(f.read().splitlines())
            stream.sendall("您好".encode())
            print(client.recv(100).decode())
            print(stream.getsockopt(socket.SOL_SOCKET,socket.SO_TYPE)==socket.SOCK_STREAM)
print(server.fileno())

with socket.socket() as sock:
    sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NOTSENT_LOWAT, 16384)
    print(sock.getsockopt(socket.IPPROTO_TCP, socket.TCP_NOTSENT_LOWAT))
    sock.setsockopt(socket.IPPROTO_IP, socket.IP_BIND_ADDRESS_NO_PORT, 1)
    sock.bind(("127.0.0.1", 0))
    print(sock.getsockname()[1], socket.INADDR_NONE == socket.INADDR_BROADCAST)

