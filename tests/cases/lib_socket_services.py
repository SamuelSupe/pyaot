import socket as s
print(s.getprotobyname("TCP"), s.getprotobyname("icmp"), s.getprotobyname("ipv6"))
print(s.getservbyname("http", "tcp"), s.getservbyport(53, "udp"))
print(s.if_indextoname(s.if_nametoindex(b'lo')))
print(all(s.if_indextoname(i) == name and s.if_nametoindex(name) == i for i,name in s.if_nameindex()))
for value in ("127.1", "0x7f.01", "127.0.0.1", "2130706433", "010.0.0.1", "1.2.3.4 ", "1.2 .9", "1..2", "256.1.1.1"):
    try:
        print(value, s.inet_ntoa(s.inet_aton(value)))
    except OSError:
        print(value, "invalid")
for ip in ("::ffff:127.0.0.1", "::abcd:1", "::", "::1"):
    print(s.inet_ntop(s.AF_INET6, s.inet_pton(s.AF_INET6, ip)))
for addr in (("127.0.0.1", 4711), ("::1", 80, 12), ("unresolvable.invalid", 0), ("127.1", 0, 0), ("::1", 0, 1<<20)):
    try:
        print(s.getnameinfo(addr, s.NI_NUMERICHOST | s.NI_NUMERICSERV))
    except (OSError, OverflowError, TypeError) as error:
        print(type(error).__name__)
