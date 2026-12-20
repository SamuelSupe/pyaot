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

def reuse(version):
    server, client = setup()
    client.maximum_version = client.minimum_version = version
    print(sorted(client.session_stats().items()))
    c, s, drive, pump = pair(server, client)
    assert c.session is None
    try:
        c.session = 42
    except TypeError as exc:
        print(exc)
    drive('do_handshake')
    s.write(b'ready')
    pump()
    assert c.read() == b'ready'
    session = c.session
    print(type(session).__name__, session == c.session, bool(session.id), session.has_ticket)
    print(session.time > 0, session.timeout > 0, session.ticket_lifetime_hint > 0, c.session_reused)
    try:
        c.session = session
    except ValueError as exc:
        print(exc)
    drive('unwrap')
    try:
        pair(server, setup()[1], session)
    except ValueError as exc:
        print(exc)
    else:
        raise AssertionError("session belongs to a different context")
    c, s, drive, pump = pair(server, client, session)
    drive('do_handshake')
    print(c.version(), c.session_reused, s.session_reused)
    assert c.session_reused
    s.write(b'second')
    pump()
    print(c.read())
    print(server.session_stats()['accept_good'], server.session_stats()['hits'], client.session_stats()['connect_good'])
    drive('unwrap')

for version in (ssl.TLSVersion.TLSv1_2, ssl.TLSVersion.TLSv1_3):
    reuse(version)
