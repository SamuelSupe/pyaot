import socket
print(socket.getaddrinfo('127.0.0.1', 80, socket.AF_INET, socket.SOCK_STREAM, 0, socket.AI_NUMERICHOST))
print(socket.getnameinfo(('127.0.0.1',1234),socket.NI_NUMERICHOST|socket.NI_NUMERICSERV))
print(socket.gethostbyname('127.0.0.1'))
print(socket.inet_ntoa(socket.inet_aton("127.1")))
print(socket.inet_ntop(socket.AF_INET6, socket.inet_pton(socket.AF_INET6, '2001:db8::2')))
print(socket.htons(1),socket.ntohl(2))
try:
    socket.getaddrinfo("invalid host",None,flags=socket.AI_NUMERICHOST)
except socket.gaierror as e:
    print(e.errno == socket.EAI_NONAME)

