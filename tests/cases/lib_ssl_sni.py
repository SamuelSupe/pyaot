import ssl

def setup():
    server = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    server.load_cert_chain("certdata/keycert3.pem")
    client = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    client.load_verify_locations("certdata/pycacert.pem")
    return server, client

def pair(server, client, session=None, host='localhost'):
    ci, co, si, so = [ssl.MemoryBIO() for _ in range(4)]
    c = client.wrap_bio(ci, co, server_hostname=host, session=session)
    s = server.wrap_bio(si, so, server_side=True)
    def pump():
        if co.pending:
            si.write(co.read())
        if so.pending:
            ci.write(so.read())
    def drive(operation):
        complete = set()
        for _ in range(40):
            for peer in (c, s):
                if peer not in complete:
                    try:
                        getattr(peer, operation)()
                        complete.add(peer)
                    except ssl.SSLWantReadError:
                        pass
                pump()
            if len(complete) == 2:
                return
        raise AssertionError(operation)
    return c, s, drive, pump

import sys
print(ssl.RAND_status(), len(ssl.RAND_bytes(13)))
for data in ('où', b'bytes', bytearray(b'array')):
    assert ssl.RAND_add(data, 0.0) is None

def test(version):
    server, client = setup()
    server.minimum_version = server.maximum_version = version
    alternate = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    alternate.load_cert_chain("certdata/keycert4.pem")
    try:
        client.sni_callback = None
    except ValueError as exc:
        print(exc)
    try:
        server.sni_callback = 4
    except TypeError as exc:
        print(exc)
    names = []
    def choose(peer, name, initial):
        names.append((name, peer is s, initial is server))
        if name == 'fakehostname':
            peer.context = alternate
        if name == 'bad.invalid':
            return ssl.ALERT_DESCRIPTION_UNRECOGNIZED_NAME
        if name == 'oops.invalid':
            raise ValueError('missing configuration')
    server.set_servername_callback(choose)
    for host in ('localhost', 'fakehostname'):
        c, s, drive, pump = pair(server, client, host=host)
        drive('do_handshake')
        print(c.version(), s.context is alternate, c.getpeercert()['subjectAltName'])
        s.write(b'host')
        pump()
        assert c.read() == b'host'
        drive('unwrap')
    client.check_hostname = False
    server.sni_callback = choose
    assert server.sni_callback is choose
    for ip in ('127.0.0.1', None):
        c, s, drive, pump = pair(server, client, host=ip)
        drive('do_handshake')
        drive('unwrap')
    old = sys.unraisablehook
    errors = []
    sys.unraisablehook = lambda args: errors.append((args.exc_type.__name__, str(args.exc_value)))
    try:
        for host in ('bad.invalid', 'oops.invalid'):
            c, s, drive, pump = pair(server, client, host=host)
            try:
                drive('do_handshake')
            except ssl.SSLError:
                pump()
                try:
                    c.do_handshake()
                except ssl.SSLWantReadError:
                    raise AssertionError('missing fatal alert')
                except ssl.SSLError:
                    print('rejected', host)
                else:
                    raise AssertionError('no peer alert')
            else:
                raise AssertionError('unexpected acceptance')
    finally:
        sys.unraisablehook = old
    print(names, errors)
    server.set_servername_callback(None)
    assert server.sni_callback is None
    c, s, drive, pump = pair(server, client, host='bad.invalid')
    drive('do_handshake')
    drive('unwrap')

for version in (ssl.TLSVersion.TLSv1_2, ssl.TLSVersion.TLSv1_3):
    test(version)
