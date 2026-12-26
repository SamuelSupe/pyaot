"""Socket API over native Linux descriptors and address resolution."""
import _net
import errno as _errno
import math as _math
import operator as _operator
import os as _os
import select as _select
import sys as _sys
import time as _time
import warnings as _warnings

for _key, _val in vars(_net).items():
    if _key.isupper():
        globals()[_key] = _val

# Additional values in the Linux IPv4, IPv6 and TCP interfaces.
EAI_ADDRFAMILY = -9
INADDR_UNSPEC_GROUP = 0xe0000000
INADDR_ALLHOSTS_GROUP = 0xe0000001
INADDR_MAX_LOCAL_GROUP = 0xe00000ff
IPPORT_RESERVED, IPPORT_USERRESERVED = 1024, 5000
IPV6_RTHDR_TYPE_0 = 0
IP_MAX_MEMBERSHIPS = 20
IP_RECVRETOPTS = IP_RETOPTS
NI_MAXSERV = 32
SO_PASSRIGHTS = 83
TCP_TX_DELAY = 37

error = OSError
timeout = TimeoutError
has_ipv6 = True
dup = _os.dup
close = _os.close
inet_aton = _net.inet_aton
if_nameindex = _net.if_nameindex


def if_nametoindex(if_name, /):
    return _net.if_nametoindex(_os.fsencode(if_name))


def if_indextoname(if_index, /):
    index = _operator.index(if_index)
    if index < 0:
        raise ValueError('negative interface index')
    return _net.if_indextoname(index)


def inet_pton(address_family, ip_string, /):
    return _net.inet_pton(_operator.index(address_family), ip_string)


def inet_ntop(address_family, packed_ip, /):
    with memoryview(packed_ip) as view:
        return _net.inet_ntop(_operator.index(address_family), view)


_default_timeout = None


class gaierror(OSError):
    def __init__(self, *args):
        super().__init__(*args)
        if len(args) >= 2:
            self.errno, self.strerror = args[:2]


class herror(OSError):
    pass


def _resolved(reply):
    code, message, result = reply
    if code:
        raise gaierror(code, message)
    return result


def CMSG_LEN(length, /):
    # Linux LP64 uses a size_t and two int fields in struct cmsghdr.
    n = _operator.index(length)
    if not 0 <= n <= 0x7fffffff - 16:
        raise OverflowError('CMSG_LEN() argument out of range')
    return 16 + n


def CMSG_SPACE(length, /):
    n = _operator.index(length)
    if not 0 <= n <= 0x7fffffff - 24:
        raise OverflowError('CMSG_SPACE() argument out of range')
    return 16 + ((n + 7) & ~7)


def gethostname():
    _sys.audit("socket.gethostname")
    return _os.uname().nodename


def _addr_args(host, port, family, type, proto, flags):
    if not isinstance(host, (str, bytes)) and host is not None:
        raise TypeError('host must be a string or None')
    if isinstance(host, str) and not host.isascii():
        host = host.encode("idna")
    if isinstance(port, int):
        port = str(int(port))
    elif not isinstance(port, (str, bytes)) and port is not None:
        raise OSError("Int or String expected")
    family, type, proto, flags = map(_operator.index, (family, type, proto, flags))
    _sys.audit("socket.getaddrinfo", host, port, family, type, proto)
    for field, value in (('host', host), ('port', port)):
        if value is not None and ('\0' if isinstance(value, str) else b'\0') in value:
            raise ValueError(f'getaddrinfo() {field} must not contain null characters')
    if isinstance(port, str):
        port = port.encode()
    return host, port, family, type, proto, flags


def getaddrinfo(host, port, family=0, type=0, proto=0, flags=0):
    return _resolved(_net.getaddrinfo(*_addr_args(host, port, family, type, proto, flags)))


def gethostbyname(hostname):
    _sys.audit("socket.gethostbyname", hostname)
    if hostname == '':
        return '0.0.0.0'
    if hostname in ('255.255.255.255', '<broadcast>'):
        return '255.255.255.255'
    return getaddrinfo(hostname, None, AF_INET, SOCK_STREAM)[0][4][0]


def gethostbyname_ex(hostname):
    entries = getaddrinfo(hostname, None, AF_INET, SOCK_STREAM, 0, AI_CANONNAME)
    return entries[0][3] or hostname, [], list(dict.fromkeys(e[4][0] for e in entries))


getnameinfo = _net.getnameinfo


def gethostbyaddr(ip_address):
    _sys.audit("socket.gethostbyaddr", ip_address)
    addr = getaddrinfo(ip_address, None, 0, SOCK_STREAM)[0][4]
    try:
        name, port = getnameinfo(addr, NI_NAMEREQD | NI_NUMERICSERV)
    except gaierror as exc:
        raise herror(1, 'Unknown host') from exc
    return name, [], [addr[0]]


def getprotobyname(name, /):
    return _net.getprotobyname(name)


def _protocol(args):
    if not args:
        return None
    if len(args) != 1 or not isinstance(args[0], str):
        raise TypeError("expected a single protocol name")
    return args[0]


def getservbyname(servicename, /, *args):
    protocol = _protocol(args)
    _sys.audit('socket.getservbyname', servicename, protocol)
    return _net.getservbyname(servicename, protocol)


def getservbyport(port, /, *args):
    protocol = _protocol(args)
    port = _operator.index(port)
    if not 0 <= port <= 65535:
        raise OverflowError('getservbyport: port must be 0-65535.')
    _sys.audit('socket.getservbyport', port, protocol)
    return _net.getservbyport(port, protocol)


def inet_ntoa(packed_ip):
    try:
        return inet_ntop(AF_INET, packed_ip)
    except ValueError:
        raise OSError("packed IP wrong length for inet_ntoa") from None


def _swap(n, size):
    n = _operator.index(n)
    if n < 0:
        raise ValueError('negative integer')
    return int.from_bytes(n.to_bytes(size, 'little'), 'big')


def htons(x):
    return _swap(x, 2)


def htonl(x):
    return _swap(x, 4)


ntohs = htons
ntohl = htonl


def _timeout(value):
    if value is None:
        return None
    if isinstance(value, (str, bytes)):
        raise TypeError("a real number is required")
    value = float(value)
    if value < 0 or _math.isnan(value):
        raise ValueError("Timeout value out of range")
    if value >= 9223372036.854776:
        raise OverflowError("timeout too large")
    return value


def setdefaulttimeout(value):
    global _default_timeout
    _default_timeout = _timeout(value)


def getdefaulttimeout():
    return _default_timeout


def _address(family, address, caller):
    if family == AF_UNIX:
        if isinstance(address, (str, bytes)):
            path = _os.fsencode(address)
        else:
            with memoryview(address) as view:
                if not view.c_contiguous:
                    raise BufferError("memoryview: underlying buffer is not C-contiguous")
                path = bytes(view)
        # Linux sun_path has 108 bytes. Only filesystem names need a
        # terminator. Check the encoded snapshot before any audit callback.
        if len(path) > (108 if path.startswith(b'\0') else 107):
            raise OSError("AF_UNIX path too long")
        return path
    if not isinstance(address, tuple):
        name = "AF_INET" if family == AF_INET else "AF_INET6"
        raise TypeError(f"{caller}(): {name} address must be tuple, not {type(address).__name__}")
    if family == AF_INET and len(address) != 2:
        raise TypeError("AF_INET address must be a pair (host, port)")
    if family == AF_INET6 and not 2 <= len(address) <= 4:
        raise TypeError("AF_INET6 address must be a tuple (host, port[, flowinfo[, scopeid]])")
    host, port = address[:2]
    if isinstance(host, (bytes, bytearray)):
        host = host.decode('ascii')
    if not isinstance(host, str):
        raise TypeError(f"str, bytes or bytearray expected, not {type(host).__name__}")
    if '\0' in host:
        raise TypeError("host name must not contain null character")
    port = _operator.index(port)
    if not 0 <= port <= 65535:
        raise OverflowError(f"{caller}(): port must be 0-65535.")
    if not host:
        host = '0.0.0.0' if family == AF_INET else '::'
    if family == AF_INET and host == '<broadcast>':
        host = '255.255.255.255'
    flow = scope = 0
    try:
        inet_pton(family, host)
    except OSError:
        result = getaddrinfo(host, None, family, SOCK_STREAM)[0][4]
        host = result[0]
        if family == AF_INET6:
            flow, scope = result[2:]
    if family == AF_INET:
        return host, port
    if len(address) > 2:
        flow = _operator.index(address[2])
    if len(address) > 3:
        scope = _operator.index(address[3])
    if not 0 <= flow <= 0xfffff:
        raise OverflowError(f"{caller}(): flowinfo must be 0-1048575.")
    return host, port, flow, scope


def _connect_target(sock, address, caller):
    target = _address(sock.family, address, caller)
    _sys.audit("socket.connect", sock, address)
    return target


def _wait(fd, writing, until):
    p = _select.poll()
    p.register(fd, _select.POLLOUT if writing else _select.POLLIN)
    while True:
        left = until - _time.monotonic()
        if left <= 0:
            raise TimeoutError("timed out")
        if p.poll(min(left * 1000, 2147483647)):
            return


@_net._freeze_type
class socket:
    __slots__ = ('_fd', '_family', '_kind', '_proto', '_timeout')

    def __init__(self, family=AF_INET, type=SOCK_STREAM, proto=0, fileno=None):
        self._fd = -1
        _sys.audit('socket.__new__', self, family, type, proto)
        family, type, proto = map(_operator.index, (family, type, proto))
        if fileno is None:
            fd = _net.open(family, type, proto)
        else:
            fd = _operator.index(fileno)
            if fd < 0:
                raise ValueError("negative file descriptor")
            actual = _net.getsockopt(fd, SOL_SOCKET, SO_TYPE, 0)
            if family == -1:
                family = _net.getsockopt(fd, SOL_SOCKET, SO_DOMAIN, 0)
            if type == -1:
                type = actual
            if proto == -1:
                proto = _net.getsockopt(fd, SOL_SOCKET, SO_PROTOCOL, 0)
        self._fd = fd
        self._family = family
        self._kind = type & ~(SOCK_NONBLOCK | SOCK_CLOEXEC)
        self._proto = proto
        self._timeout = 0.0 if type & SOCK_NONBLOCK else _default_timeout
        if self._timeout is not None:
            self.settimeout(self._timeout)

    family = property(lambda self: self._family)
    type = property(lambda self: self._kind)
    proto = property(lambda self: self._proto)

    def __repr__(self):
        return (f'<socket object, fd={self._fd}, family={self._family}, '
                f'type={self._kind}, proto={self._proto}>')

    def fileno(self):
        return self._fd

    def close(self):
        fd = self._fd
        self._fd = -1
        if fd >= 0:
            _os.close(fd)

    def __del__(self):
        if getattr(self, '_fd', -1) >= 0:
            try:
                _warnings.warn(f'unclosed {self!r}', ResourceWarning, source=self)
            finally:
                try:
                    socket.close(self)
                except OSError:
                    pass

    def detach(self):
        fd = self._fd
        self._fd = -1
        return fd

    def setblocking(self, flag):
        self.settimeout(None if flag else 0.0)

    def getblocking(self):
        return self._timeout != 0

    def settimeout(self, value):
        value = _timeout(value)
        _os.set_blocking(self._fd, value is None)
        self._timeout = value

    def gettimeout(self):
        return self._timeout

    @property
    def timeout(self):
        return self._timeout

    def getsockname(self):
        return _net.getsockname(self._fd)

    def getpeername(self):
        return _net.getpeername(self._fd)

    def bind(self, address):
        target = _address(self.family, address, "bind")
        _sys.audit("socket.bind", self, address)
        _net.bind(self._fd, target)

    def listen(self, backlog=min(128, SOMAXCONN)):
        _net.listen(self._fd, _operator.index(backlog))

    def _accept(self):
        return self._io(False, _net.accept)

    def _io(self, writing, fn, *args):
        if not self._timeout:
            return fn(self._fd, *args)
        until = _time.monotonic() + self._timeout
        while True:
            try:
                return fn(self._fd, *args)
            except BlockingIOError:
                _wait(self._fd, writing, until)

    def connect(self, address):
        socket._connect(self, _connect_target(self, address, "connect"))

    def _connect(self, target):
        try:
            _net.connect(self._fd, target)
        except OSError as exc:
            if not self._timeout or exc.errno not in (_errno.EINPROGRESS, _errno.EALREADY, _errno.EINTR):
                if exc.errno == _errno.EINPROGRESS:
                    e = BlockingIOError(exc.errno, _os.strerror(exc.errno))
                    e.errno = exc.errno
                    raise e from None
                raise
            _wait(self._fd, True, _time.monotonic() + self._timeout)
            failure = self.getsockopt(SOL_SOCKET, SO_ERROR)
            if failure and failure != _errno.EISCONN:
                _raise_error(failure)

    def connect_ex(self, address):
        # Conversion and audit failures propagate even if they have an errno.
        target = _connect_target(self, address, "connect_ex")
        try:
            socket._connect(self, target)
            return 0
        except TimeoutError as exc:
            return exc.errno if exc.errno is not None else _errno.EAGAIN
        except OSError as exc:
            if exc.errno is None:
                raise
            return exc.errno

    def shutdown(self, how):
        _net.shutdown(self._fd, how)

    def getsockopt(self, level, optname, buflen=0):
        return _net.getsockopt(self._fd, level, optname, buflen)

    def setsockopt(self, *args):
        if len(args) < 3:
            raise TypeError(f'setsockopt() takes at least 3 arguments ({len(args)} given)')
        if len(args) > 4:
            raise TypeError(f'setsockopt() takes at most 4 arguments ({len(args)} given)')
        level, optname = map(_operator.index, args[:2])
        value = args[2]
        if value is None:
            if len(args) < 4:
                raise TypeError('setsockopt() requires 4 arguments when the third argument is None')
            return _net.setsockopt(self._fd, level, optname, None, _operator.index(args[3]) & 0xffffffff)
        if len(args) == 4:
            raise TypeError('setsockopt() only takes 4 arguments when the third argument is None')
        if hasattr(type(value), '__index__'):
            return _net.setsockopt(self._fd, level, optname, _operator.index(value))
        try:
            view = memoryview(value)
        except TypeError:
            raise TypeError('socket option should be int, bytes-like object or None') from None
        with view:
            return _net.setsockopt(self._fd, level, optname, view)

    def recv(self, bufsize, flags=0):
        if bufsize == 0:
            return b''
        return self._io(False, _net.recv, _operator.index(bufsize), flags)

    def recvfrom(self, bufsize, flags=0):
        return self._io(False, _net.recvfrom, _operator.index(bufsize), flags)

    def _readinto(self, buf, n, flags, sender):
        with memoryview(buf) as view:
            if view.readonly or not view.c_contiguous:
                raise TypeError('expected a read-write bytes-like object')
            raw = view.cast('B')
            if n == 0:
                n = len(raw)
            elif n > len(raw):
                raise ValueError("buffer too small for requested bytes")
            if sender:
                data, peer = self.recvfrom(n, flags)
            else:
                data = self.recv(n, flags)
            raw[:len(data)] = data
            return (len(data), peer) if sender else len(data)

    def recv_into(self, buffer, nbytes=0, flags=0):
        return self._readinto(buffer, nbytes, flags, False)

    def recvfrom_into(self, buffer, nbytes=0, flags=0):
        return self._readinto(buffer, nbytes, flags, True)

    def send(self, data, flags=0):
        return self._io(True, _net.send, data, flags)

    def sendto(self, data, *args):
        if len(args) == 1:
            flags, address = 0, args[0]
        elif len(args) == 2:
            flags, address = args
        else:
            raise TypeError(f"sendto() takes 2 or 3 arguments ({len(args)+1} given)")
        try:
            view = memoryview(data)
        except TypeError:
            raise TypeError(f"a bytes-like object is required, not '{type(data).__name__}'") from None
        with view:
            flags = _operator.index(flags)
            target = _address(self.family, address, "sendto")
            _sys.audit("socket.sendto", self, address)
            return self._io(True, _net.sendto, view, flags, target)

    def sendmsg(self, buffers, ancdata=(), flags=0, address=None, /):
        flags = _operator.index(flags)
        target = None if address is None else _address(self.family, address, "sendmsg")
        _sys.audit("socket.sendmsg", self, address)
        # Snapshot each iterable before a __buffer__ callback can mutate it.
        # Keep the exports alive across retries, including ancillary payloads.
        data = []
        controls = []
        try:
            for item in tuple(buffers):
                data.append(memoryview(item))
            for item in tuple(ancdata):
                if not isinstance(item, tuple) or len(item) != 3:
                    raise TypeError("ancillary data must contain 3-tuples")
                level, kind, value = item
                controls.append((_operator.index(level), _operator.index(kind), memoryview(value)))
            return self._io(True, _net.sendmsg, data, controls, flags, target)
        finally:
            for view in data:
                view.release()
            for _, _, view in controls:
                view.release()

    def recvmsg(self, bufsize, ancbufsize=0, flags=0, /):
        return self._io(False, _net.recvmsg, _operator.index(bufsize),
                        _operator.index(ancbufsize), _operator.index(flags))

    def recvmsg_into(self, buffers, ancbufsize=0, flags=0, /):
        views = []
        try:
            for item in tuple(buffers):
                view = memoryview(item)
                views.append(view)
                if view.readonly or not view.c_contiguous:
                    raise TypeError('recvmsg_into() needs writable contiguous buffers')
            return self._io(False, _net.recvmsg, tuple(views),
                            _operator.index(ancbufsize), _operator.index(flags))
        finally:
            for view in views:
                view.release()

    def sendall(self, data, flags=0):
        until = _time.monotonic() + self._timeout if self._timeout else None
        with memoryview(data).cast('B') as view:
            pos = 0
            while True:
                try:
                    count = _net.send(self._fd, view[pos:], flags)
                except BlockingIOError:
                    if until is None:
                        raise
                    _wait(self._fd, True, until)
                    continue
                pos += count
                if pos >= len(view):
                    return
                if not count:
                    raise BrokenPipeError("socket connection broken")


def _raise_error(code):
    kind = {_errno.ECONNREFUSED:ConnectionRefusedError, _errno.ECONNRESET:ConnectionResetError,
            _errno.ETIMEDOUT:TimeoutError, _errno.EPIPE:BrokenPipeError}.get(code,OSError)
    e = kind(code, _os.strerror(code))
    e.errno = code
    raise e


def socketpair(family=AF_UNIX, type=SOCK_STREAM, proto=0):
    a,b = _net.pair(family, type, proto)
    return socket(family, type, proto, a), socket(family, type, proto, b)


SocketType = socket
