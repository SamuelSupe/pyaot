import socket
with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as a, socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as b:
    a.settimeout(1)
    a.bind(("127.0.0.1",0))
    b.bind(("127.0.0.1",0))
    print(b.sendto(b"ping",a.getsockname()))
    x=bytearray(5)
    n,addr=a.recvfrom_into(x)
    print(n,bytes(x),addr==b.getsockname())
    a.sendto(b"pong",addr)
    b.settimeout(1)
    print(b.recvfrom(4)[0])

