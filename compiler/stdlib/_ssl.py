"""SSL bindings for the bundled ssl module. Public constants follow PSF 3.15."""
import operator
import os
import time
import _socket
import _tls
import _weakref
from _net import _freeze_type

ALERT_DESCRIPTION_ACCESS_DENIED = 49
ALERT_DESCRIPTION_BAD_CERTIFICATE = 42
ALERT_DESCRIPTION_BAD_CERTIFICATE_HASH_VALUE = 114
ALERT_DESCRIPTION_BAD_CERTIFICATE_STATUS_RESPONSE = 113
ALERT_DESCRIPTION_BAD_RECORD_MAC = 20
ALERT_DESCRIPTION_CERTIFICATE_EXPIRED = 45
ALERT_DESCRIPTION_CERTIFICATE_REVOKED = 44
ALERT_DESCRIPTION_CERTIFICATE_UNKNOWN = 46
ALERT_DESCRIPTION_CERTIFICATE_UNOBTAINABLE = 111
ALERT_DESCRIPTION_CLOSE_NOTIFY = 0
ALERT_DESCRIPTION_DECODE_ERROR = 50
ALERT_DESCRIPTION_DECOMPRESSION_FAILURE = 30
ALERT_DESCRIPTION_DECRYPT_ERROR = 51
ALERT_DESCRIPTION_HANDSHAKE_FAILURE = 40
ALERT_DESCRIPTION_ILLEGAL_PARAMETER = 47
ALERT_DESCRIPTION_INSUFFICIENT_SECURITY = 71
ALERT_DESCRIPTION_INTERNAL_ERROR = 80
ALERT_DESCRIPTION_NO_RENEGOTIATION = 100
ALERT_DESCRIPTION_PROTOCOL_VERSION = 70
ALERT_DESCRIPTION_RECORD_OVERFLOW = 22
ALERT_DESCRIPTION_UNEXPECTED_MESSAGE = 10
ALERT_DESCRIPTION_UNKNOWN_CA = 48
ALERT_DESCRIPTION_UNKNOWN_PSK_IDENTITY = 115
ALERT_DESCRIPTION_UNRECOGNIZED_NAME = 112
ALERT_DESCRIPTION_UNSUPPORTED_CERTIFICATE = 43
ALERT_DESCRIPTION_UNSUPPORTED_EXTENSION = 110
ALERT_DESCRIPTION_USER_CANCELLED = 90
CERT_NONE = 0
CERT_OPTIONAL = 1
CERT_REQUIRED = 2
ENCODING_DER = 2
ENCODING_PEM = 1
HOSTFLAG_ALWAYS_CHECK_SUBJECT = 1
HOSTFLAG_MULTI_LABEL_WILDCARDS = 8
HOSTFLAG_NEVER_CHECK_SUBJECT = 32
HOSTFLAG_NO_PARTIAL_WILDCARDS = 4
HOSTFLAG_NO_WILDCARDS = 2
HOSTFLAG_SINGLE_LABEL_SUBDOMAINS = 16
OP_ALL = 2147483728
OP_CIPHER_SERVER_PREFERENCE = 4194304
OP_ENABLE_KTLS = 8
OP_ENABLE_MIDDLEBOX_COMPAT = 1048576
OP_IGNORE_UNEXPECTED_EOF = 128
OP_LEGACY_SERVER_CONNECT = 4
OP_NO_COMPRESSION = 131072
OP_NO_RENEGOTIATION = 1073741824
OP_NO_SSLv2 = 0
OP_NO_SSLv3 = 33554432
OP_NO_TICKET = 16384
OP_NO_TLSv1 = 67108864
OP_NO_TLSv1_1 = 268435456
OP_NO_TLSv1_2 = 134217728
OP_NO_TLSv1_3 = 536870912
OP_SINGLE_DH_USE = 0
OP_SINGLE_ECDH_USE = 0
PROTOCOL_SSLv23 = 2
PROTOCOL_TLS = 2
PROTOCOL_TLS_CLIENT = 16
PROTOCOL_TLS_SERVER = 17
PROTOCOL_TLSv1 = 3
PROTOCOL_TLSv1_1 = 4
PROTOCOL_TLSv1_2 = 5
PROTO_MAXIMUM_SUPPORTED = -1
PROTO_MINIMUM_SUPPORTED = -2
PROTO_SSLv3 = 768
PROTO_TLSv1 = 769
PROTO_TLSv1_1 = 770
PROTO_TLSv1_2 = 771
PROTO_TLSv1_3 = 772
SSL_ERROR_EOF = 8
SSL_ERROR_INVALID_ERROR_CODE = 10
SSL_ERROR_SSL = 1
SSL_ERROR_SYSCALL = 5
SSL_ERROR_WANT_CONNECT = 7
SSL_ERROR_WANT_READ = 2
SSL_ERROR_WANT_WRITE = 3
SSL_ERROR_WANT_X509_LOOKUP = 4
SSL_ERROR_ZERO_RETURN = 6
VERIFY_ALLOW_PROXY_CERTS = 64
VERIFY_CRL_CHECK_CHAIN = 12
VERIFY_CRL_CHECK_LEAF = 4
VERIFY_DEFAULT = 0
VERIFY_X509_PARTIAL_CHAIN = 524288
VERIFY_X509_STRICT = 32
VERIFY_X509_TRUSTED_FIRST = 32768
_DEFAULT_CIPHERS = '@SECLEVEL=2:ECDH+AESGCM:ECDH+CHACHA20:ECDH+AES:DHE+AES:!aNULL:!eNULL:!aDSS:!SHA1:!AESCCM'

OPENSSL_VERSION = _tls.version
OPENSSL_VERSION_NUMBER = _tls.version_number
OPENSSL_VERSION_INFO = ((OPENSSL_VERSION_NUMBER >> 28) & 15,
                        (OPENSSL_VERSION_NUMBER >> 20) & 255,
                        (OPENSSL_VERSION_NUMBER >> 12) & 255,
                        (OPENSSL_VERSION_NUMBER >> 4) & 255,
                        OPENSSL_VERSION_NUMBER & 15)
_OPENSSL_API_VERSION = OPENSSL_VERSION_INFO
HAS_ECDH = HAS_SNI = HAS_ALPN = HAS_TLSv1_2 = HAS_TLSv1_3 = HAS_TLS_UNIQUE = True
HAS_NPN = HAS_SSLv2 = HAS_SSLv3 = HAS_TLSv1 = HAS_TLSv1_1 = False
HAS_PSK = HAS_PSK_TLS13 = False
HAS_PHA = True


class SSLError(OSError):
    library = reason = None

    def __str__(self):
        if len(self.args) == 2:
            return str(self.args[1])
        return super().__str__()


class SSLCertVerificationError(SSLError, ValueError):
    pass


class SSLWantReadError(SSLError):
    pass


class SSLWantWriteError(SSLError):
    pass


class SSLZeroReturnError(SSLError):
    pass


class SSLSyscallError(SSLError):
    pass


class SSLEOFError(SSLError):
    pass


def _check(fn, *args):
    try:
        return fn(*args)
    except OSError as exc:
        message = str(exc)
        error = SSLError(SSL_ERROR_SSL, message)
        if message.startswith('[') and '] ' in message:
            fields = message[1:message.index('] ')].split(': ', 1)
            if len(fields) == 2:
                error.library, error.reason = fields
        raise error from None


def RAND_bytes(num, /):
    return _tls.rand_bytes(operator.index(num))


def RAND_status():
    return _tls.rand_status()


def RAND_add(data, entropy, /):
    if isinstance(data, str):
        data = data.encode()
    return _tls.rand_add(data, float(entropy))


def get_sigalgs():
    return _check(_tls.sigalgs)


_oids = ((129, 'serverAuth', 'TLS Web Server Authentication', '1.3.6.1.5.5.7.3.1'),
         (130, 'clientAuth', 'TLS Web Client Authentication', '1.3.6.1.5.5.7.3.2'),
         (13, 'CN', 'commonName', '2.5.4.3'),
         (14, 'C', 'countryName', '2.5.4.6'),
         (17, 'O', 'organizationName', '2.5.4.10'),
         (18, 'OU', 'organizationalUnitName', '2.5.4.11'))


def txt2obj(txt, name=False):
    for item in _oids:
        if item[3] == txt or name and txt in item[1:3]:
            return item
    raise ValueError('unknown object ' + repr(txt))


def nid2obj(nid, /):
    for item in _oids:
        if item[0] == nid:
            return item
    raise ValueError('unknown NID ' + str(nid))


def get_default_verify_paths():
    return ('SSL_CERT_FILE', '/etc/ssl/certs/ca-certificates.crt',
            'SSL_CERT_DIR', '/etc/ssl/certs')


def _load(path):
    with open(os.fspath(path), 'rb') as file:
        return file.read()


def _test_decode_cert(path, /):
    return _tls.cert_info(_check(_tls.certificates, _load(path), True)[0])


class MemoryBIO:
    def __init__(self):
        self._data = bytearray()
        self._eof = False

    @property
    def pending(self):
        return len(self._data)

    @property
    def eof(self):
        return self._eof and not self._data

    def read(self, size=-1):
        size = operator.index(size)
        if size < 0 or size >= len(self._data):
            data = bytes(self._data)
            self._data.clear()
        else:
            data = bytes(self._data[:size])
            del self._data[:size]
        return data

    def write(self, b, /):
        if self._eof:
            raise SSLError("cannot write() after write_eof()")
        view = memoryview(b)
        if not view.c_contiguous:
            raise BufferError("memoryview: underlying buffer is not C-contiguous")
        self._data.extend(view.tobytes())
        return view.nbytes

    def write_eof(self):
        self._eof = True


class Certificate:
    def __new__(cls, *args, **kwargs):
        raise TypeError("cannot create '_ssl.Certificate' instances")

    @classmethod
    def _from_der(cls, der):
        self = object.__new__(cls)
        self._der = der
        return self

    def public_bytes(self, encoding=ENCODING_PEM):
        if encoding == ENCODING_DER:
            return self._der
        if encoding == ENCODING_PEM:
            from ssl import DER_cert_to_PEM_cert
            return DER_cert_to_PEM_cert(self._der)
        raise ValueError("Unsupported encoding")

    def get_info(self):
        return _tls.cert_info(self._der)


class SSLSession:
    __slots__ = ('_handle', '_id', '_time', '_timeout', '_ticket', '_lifetime')

    def __new__(cls, *args, **kwargs):
        raise TypeError("cannot create '_ssl.SSLSession' instances")

    @classmethod
    def _from_native(cls, data):
        self = object.__new__(cls)
        self._handle, self._id, self._time, self._timeout, self._ticket, self._lifetime = data
        return self

    id = property(lambda self: self._id)
    time = property(lambda self: self._time)
    timeout = property(lambda self: self._timeout)
    has_ticket = property(lambda self: self._ticket)
    ticket_lifetime_hint = property(lambda self: self._lifetime)

    def __eq__(self, other):
        if type(other) is not SSLSession:
            return NotImplemented
        return self.id == other.id


def _setting(key, validate=operator.index):
    def get(self):
        if self._fixed and key in ('minimum', 'maximum'):
            return PROTO_MINIMUM_SUPPORTED if key == 'minimum' else PROTO_MAXIMUM_SUPPORTED
        return self._cfg[key]

    def set(self, value):
        value = validate(value)
        if key == 'options':
            if value < 0:
                raise ValueError('options must be non-negative')
            if value >= 1 << 64:
                raise OverflowError('options too large')
            deprecated = OP_NO_SSLv3 | OP_NO_TLSv1 | OP_NO_TLSv1_1 | OP_NO_TLSv1_2 | OP_NO_TLSv1_3
            if value & deprecated & ~self._cfg[key]:
                import warnings
                warnings.warn('ssl.OP_NO_SSL*/ssl.OP_NO_TLS* options are deprecated',
                              DeprecationWarning, stacklevel=3)
        if key in ('minimum', 'maximum'):
            if self._fixed:
                raise ValueError('The context uses a fixed protocol version.')
            if key == 'minimum' and value == PROTO_MAXIMUM_SUPPORTED:
                value = PROTO_TLSv1_3
            elif key == 'maximum' and value == PROTO_MINIMUM_SUPPORTED:
                value = PROTO_TLSv1
        self._cfg[key] = value
        self._native = None

    return property(get, set)


def _version(n):
    n = operator.index(n)
    if n not in (-1, -2, 768, 769, 770, 771, 772):
        raise ValueError("Unsupported protocol version")
    return n


class _SSLContext:
    def __new__(cls, protocol, /):
        protocol = operator.index(protocol)
        if protocol not in (PROTOCOL_TLS, PROTOCOL_TLS_CLIENT, PROTOCOL_TLS_SERVER,
                            PROTOCOL_TLSv1, PROTOCOL_TLSv1_1, PROTOCOL_TLSv1_2):
            raise ValueError("invalid or unsupported protocol version")
        self = object.__new__(cls)
        self._protocol = protocol
        self._sni_callback = None
        self._check_hostname = protocol == PROTOCOL_TLS_CLIENT
        self._host_flags_value = HOSTFLAG_NO_PARTIAL_WILDCARDS
        self._native = None
        fixed = {PROTOCOL_TLSv1: PROTO_TLSv1, PROTOCOL_TLSv1_1: PROTO_TLSv1_1,
                 PROTOCOL_TLSv1_2: PROTO_TLSv1_2}.get(protocol)
        self._fixed = fixed
        if fixed or protocol == PROTOCOL_TLS:
            import warnings
            name = {PROTOCOL_TLS: 'PROTOCOL_TLS', PROTOCOL_TLSv1: 'PROTOCOL_TLSv1',
                    PROTOCOL_TLSv1_1: 'PROTOCOL_TLSv1_1', PROTOCOL_TLSv1_2: 'PROTOCOL_TLSv1_2'}[protocol]
            warnings.warn(f'ssl.{name} is deprecated', DeprecationWarning, stacklevel=3)
        self._cfg = dict(minimum=fixed or PROTO_TLSv1_2, maximum=fixed or PROTO_MAXIMUM_SUPPORTED,
                         options=OP_ALL | OP_NO_SSLv3 | OP_NO_COMPRESSION | OP_CIPHER_SERVER_PREFERENCE | OP_ENABLE_MIDDLEBOX_COMPAT,
                         verify=CERT_REQUIRED if self._check_hostname else CERT_NONE,
                         flags=VERIFY_X509_TRUSTED_FIRST, ciphers=_DEFAULT_CIPHERS, suites=None,
                         groups=None, client_sigalgs=None, server_sigalgs=None, dh=None,
                         tickets=2, pha=False, roots=(), paths=(), identity=None, alpn=b'')
        return self

    def __init__(self, *args, **kwargs):
        # The public SSLContext consumes protocol in __new__. Additional
        # arguments are for subclasses. Certificates use load_cert_chain().
        pass

    @property
    def _host_flags(self):
        return self._host_flags_value

    @_host_flags.setter
    def _host_flags(self, value):
        self._host_flags_value = operator.index(value)

    protocol = property(lambda self: self._protocol)
    minimum_version = _setting("minimum", _version)
    maximum_version = _setting("maximum", _version)
    options = _setting("options")
    verify_flags = _setting("flags")
    post_handshake_auth = _setting("pha", bool)

    @property
    def verify_mode(self):
        return self._cfg["verify"]

    @verify_mode.setter
    def verify_mode(self, value):
        value = operator.index(value)
        if value not in (CERT_REQUIRED, CERT_NONE, CERT_OPTIONAL):
            raise ValueError("invalid value for verify_mode")
        if self._check_hostname and value == CERT_NONE:
            raise ValueError("Cannot set verify_mode to CERT_NONE when check_hostname is enabled.")
        self._cfg['verify'] = value
        self._native = None

    @property
    def check_hostname(self):
        return self._check_hostname

    @check_hostname.setter
    def check_hostname(self, value):
        if value and self.verify_mode == CERT_NONE:
            self.verify_mode = CERT_REQUIRED
        self._check_hostname = bool(value)

    @property
    def num_tickets(self):
        return self._cfg['tickets']

    @num_tickets.setter
    def num_tickets(self, n):
        if self._protocol != PROTOCOL_TLS_SERVER:
            raise ValueError('SSLContext is not a server context.')
        n = operator.index(n)
        if n < 0:
            raise ValueError('value must be non-negative')
        self._cfg['tickets'] = n
        self._native = None

    @property
    def sni_callback(self):
        return self._sni_callback

    @sni_callback.setter
    def sni_callback(self, value):
        if self.protocol == PROTOCOL_TLS_CLIENT:
            raise ValueError("sni_callback cannot be set on TLS_CLIENT context")
        if value is not None and not callable(value):
            self._sni_callback = None
            raise TypeError("not a callable object")
        self._sni_callback = value

    @property
    def _msg_callback(self):
        return None

    @_msg_callback.setter
    def _msg_callback(self, value):
        if value is not None:
            raise NotImplementedError("TLS message tracing is not supported")

    def _update(self, **values):
        settings = self._cfg.copy()
        settings.update(values)
        ctx = _check(_tls.context, settings)
        self._cfg = settings
        self._native = ctx

    def set_ciphers(self, cipherlist, /):
        self._update(ciphers=cipherlist)

    def set_ciphersuites(self, cipherlist, /):
        self._update(suites=cipherlist)

    def set_ecdh_curve(self, name, /):
        name = os.fsdecode(name)
        if ':' in name:
            raise ValueError('expected a single curve name')
        try:
            self._update(groups=name)
        except SSLError:
            raise ValueError('unknown elliptic curve name %r' % name) from None

    def set_groups(self, groups, /):
        if not isinstance(groups, str):
            raise TypeError('groups must be a string')
        self._update(groups=groups)

    def get_groups(self, *, include_aliases=False):
        if self._native is None:
            self._update()
        return _check(_tls.groups, self._native, include_aliases)

    def set_client_sigalgs(self, sigalgs, /):
        if not isinstance(sigalgs, str):
            raise TypeError('sigalgs must be a string')
        self._update(client_sigalgs=sigalgs)

    def set_server_sigalgs(self, sigalgs, /):
        if not isinstance(sigalgs, str):
            raise TypeError('sigalgs must be a string')
        self._update(server_sigalgs=sigalgs)

    def load_dh_params(self, dhfile, /):
        data = _load(dhfile)
        try:
            self._update(dh=data)
        except SSLError:
            if b'-----BEGIN DH PARAMETERS-----' in data or b'-----BEGIN X9.42 DH PARAMETERS-----' in data:
                raise
            exc = SSLError(SSL_ERROR_SSL, '[PEM: NO_START_LINE] no start line')
            exc.library, exc.reason = 'PEM', 'NO_START_LINE'
            raise exc from None

    def _set_alpn_protocols(self, data, /):
        self._update(alpn=bytes(data))

    def load_cert_chain(self, certfile, keyfile=None, password=None):
        cert = _load(certfile)
        key = cert if keyfile is None else _load(keyfile)
        provider = password if callable(password) else None
        if provider is not None:
            password = None
        if password is not None and not isinstance(password, (str, bytes, bytearray)):
            raise TypeError('password should be a string or callable')
        if isinstance(password, str):
            password = password.encode()
        credentials = _check(_tls.credentials, cert, key, password)
        if credentials is None:
            if provider is None:
                raise SSLError(SSL_ERROR_SSL, 'PEM routines: password required')
            password = provider()
            if not isinstance(password, (str, bytes, bytearray)):
                raise TypeError('password callback must return a string')
            if isinstance(password, str):
                password = password.encode()
            credentials = _check(_tls.credentials, cert, key, password)
        self._update(identity=credentials)

    def load_verify_locations(self, cafile=None, capath=None, cadata=None):
        if cafile is None and capath is None and cadata is None:
            raise TypeError("cafile, capath and cadata cannot be all omitted")
        roots = list(self._cfg["roots"])
        paths = list(self._cfg["paths"])
        if cadata is not None:
            if isinstance(cadata, str):
                roots.extend(_check(_tls.certificates, cadata.encode('ascii'), True))
            else:
                roots.extend(_check(_tls.certificates, cadata, False))
        if cafile is not None:
            roots.extend(_check(_tls.certificates, _load(cafile), True))
        if capath is not None:
            paths.extend(os.fsdecode(capath).split(os.pathsep))
        self._update(roots=tuple(dict.fromkeys(roots)), paths=tuple(dict.fromkeys(paths)))

    def set_default_verify_paths(self):
        env_file, filename, env_dir, directory = get_default_verify_paths()
        filename = os.environ.get(env_file, filename)
        directory = os.environ.get(env_dir, directory)
        self.load_verify_locations(filename if os.path.isfile(filename) else None, directory)

    def session_stats(self):
        if self._native is None:
            self._update()
        return _check(_tls.session_stats, self._native)

    @property
    def security_level(self):
        if self._native is None:
            self._update()
        return _check(_tls.security_level, self._native)

    def get_ciphers(self):
        if self._native is None:
            self._update()
        return _check(_tls.ciphers, self._native)

    def get_ca_certs(self, binary_form=False):
        return [der if binary_form else _tls.cert_info(der)
                for der in self._cfg["roots"] if _tls.is_ca(der)]

    def cert_store_stats(self):
        count = len(self._cfg['roots'])
        return {'x509': count, 'crl': 0, 'x509_ca': len(self.get_ca_certs(True))}

    def _wrap_socket(self, sock, server_side, server_hostname, *, owner=None, session=None):
        return _SSLSocket(self, sock, None, None, server_side, server_hostname, owner, session)

    def _wrap_bio(self, incoming, outgoing, server_side, server_hostname=None, *, owner=None, session=None):
        if not isinstance(incoming, MemoryBIO) or not isinstance(outgoing, MemoryBIO):
            raise TypeError("expected a MemoryBIO")
        return _SSLSocket(self, None, incoming, outgoing, server_side, server_hostname, owner, session)


class _SSLSocket:
    def __init__(self, context, sock, incoming, outgoing, server_side, server_hostname, owner, session):
        if server_hostname is not None and '\x00' in server_hostname:
            raise TypeError("argument must be encoded string without null bytes, not str")
        if server_side and context.protocol == PROTOCOL_TLS_CLIENT:
            raise SSLError("Cannot create a server socket with a PROTOCOL_TLS_CLIENT context")
        if not server_side and context.protocol == PROTOCOL_TLS_SERVER:
            raise SSLError("Cannot create a client socket with a PROTOCOL_TLS_SERVER context")
        if context._native is None:
            context._update()
        settings = dict(server=bool(server_side), host=server_hostname,
                        check=context.check_hostname, host_flags=context._host_flags,
                        pha=context.post_handshake_auth, sni=bool(server_side),
                        fd=None if sock is None else sock.fileno())
        self._ssl = _check(_tls.connect, context._native, settings)
        self._context = context
        self._in_sni = False
        self.owner = owner
        self._verified = context.verify_mode != CERT_NONE
        self.server_hostname = server_hostname
        self.server_side = bool(server_side)
        self._sock = sock
        self._in = incoming
        self._out = outgoing
        if session is not None:
            self.session = session

    @property
    def owner(self):
        return self._owner() if self._owner is not None else None

    @owner.setter
    def owner(self, value):
        self._owner = _weakref.ref(value) if value is not None else None

    @property
    def context(self):
        return self._context

    @context.setter
    def context(self, value):
        if not isinstance(value, _SSLContext):
            raise TypeError("The value must be a SSLContext")
        if value._native is None:
            value._update()
        _check(_tls.set_context, self._ssl, value._native)
        self._context = value
        self._verified = value.verify_mode != CERT_NONE

    def _handle_sni(self, name):
        callback = self._context.sni_callback
        result = None
        if callback is not None:
            peer = self.owner if self._owner is not None else self._sock
            if self._owner is not None and peer is None:
                _tls.sni_result(self._ssl, ALERT_DESCRIPTION_INTERNAL_ERROR)
                raise SSLError(SSL_ERROR_SSL, 'callback failed')
            self._in_sni = True
            try:
                servername = name.decode('ascii') if name is not None else None
                result = callback(self if peer is None else peer, servername, self._context)
                if result is not None:
                    try:
                        result = operator.index(result) & 255
                    except BaseException as exc:
                        _tls.callback_error(exc, result)
                        result = ALERT_DESCRIPTION_INTERNAL_ERROR
            except BaseException as exc:
                _tls.callback_error(exc, callback)
                result = ALERT_DESCRIPTION_HANDSHAKE_FAILURE
            finally:
                self._in_sni = False
        _tls.sni_result(self._ssl, result)

    @property
    def session(self):
        data = _tls.info(self._ssl, 'session')
        if data is not None:
            return SSLSession._from_native(data)

    @session.setter
    def session(self, value):
        if type(value) is not SSLSession:
            raise TypeError("Value is not a SSLSession.")
        _check(_tls.set_session, self._ssl, value._handle)

    @property
    def session_reused(self):
        return _tls.info(self._ssl, 'reused')

    def _operation(self, name, arg=None):
        if self._in_sni:
            raise RuntimeError('reentrant SSL operation')
        timeout = None if self._sock is None else self._sock.gettimeout()
        deadline = time.monotonic() + timeout if timeout else None
        if self._in is not None:
            data = self._in.read()
            _tls.feed(self._ssl, data, self._in.eof)
        while True:
            code, result, verify, message = _tls.step(self._ssl, name, arg)
            if self._out is not None:
                data = _tls.drain(self._ssl)
                if data:
                    self._out.write(data)
            if code == -2:
                self._handle_sni(result)
                continue
            if code == 0:
                return result
            if code in (SSL_ERROR_WANT_READ, SSL_ERROR_WANT_WRITE) and deadline is not None:
                _socket._wait(self._sock.fileno(), code == SSL_ERROR_WANT_WRITE, deadline)
                continue
            if verify and code == SSL_ERROR_SSL:
                exc = SSLCertVerificationError(code, '[SSL: CERTIFICATE_VERIFY_FAILED] certificate verify failed: ' + message)
                exc.verify_code = verify
                exc.verify_message = message
                exc.reason = 'CERTIFICATE_VERIFY_FAILED'
            else:
                error = {SSL_ERROR_WANT_READ: SSLWantReadError, SSL_ERROR_WANT_WRITE: SSLWantWriteError,
                         SSL_ERROR_ZERO_RETURN: SSLZeroReturnError, SSL_ERROR_EOF: SSLEOFError,
                         SSL_ERROR_SYSCALL: SSLSyscallError}.get(code, SSLError)
                exc = error(code, message)
            exc.errno = code
            exc.library = 'SSL'
            raise exc

    def do_handshake(self):
        self._operation('handshake')

    def read(self, size=1024, buffer=None):
        size = operator.index(size)
        if buffer is None:
            return self._operation('read', size)
        view = memoryview(buffer).cast('B')
        if view.readonly:
            raise TypeError("read() argument 2 must be read-write bytes-like object")
        data = self._operation('read', min(size, len(view)) if size > 0 else len(view))
        view[:len(data)] = data
        return len(data)

    def write(self, data, /):
        return self._operation('write', data)

    def pending(self):
        return _tls.info(self._ssl, 'pending')

    def shutdown(self):
        self._operation('shutdown')
        return self._sock

    def getpeercert(self, binary_form=False):
        if not _tls.info(self._ssl, 'established'):
            raise ValueError("handshake not done yet")
        cert = _tls.info(self._ssl, 'peer')
        if cert is None or binary_form:
            return cert
        return _tls.cert_info(cert) if self._verified else {}

    def get_unverified_chain(self):
        return [Certificate._from_der(c) for c in _tls.info(self._ssl, 'chain')]

    def get_verified_chain(self):
        if not self._verified:
            return self.get_unverified_chain()
        return [Certificate._from_der(c) for c in _tls.info(self._ssl, 'verified')]

    def selected_alpn_protocol(self):
        result = _tls.info(self._ssl, 'alpn')
        return result.decode('ascii') if result is not None else None

    def version(self):
        return _tls.info(self._ssl, 'version')

    def group(self):
        return _tls.info(self._ssl, 'group')

    def cipher(self):
        return _tls.info(self._ssl, 'cipher')

    def compression(self):
        return None

    def get_channel_binding(self, cb_type='tls-unique'):
        if cb_type != 'tls-unique':
            raise ValueError('unsupported channel binding type')
        return _tls.info(self._ssl, 'binding')

    def verify_client_post_handshake(self):
        return _check(_tls.post_auth, self._ssl)



for _type in (_SSLContext, _SSLSocket, MemoryBIO, Certificate, SSLSession,
              SSLError, SSLCertVerificationError, SSLWantReadError, SSLWantWriteError,
              SSLZeroReturnError, SSLSyscallError, SSLEOFError):
    _freeze_type(_type)
del _type
