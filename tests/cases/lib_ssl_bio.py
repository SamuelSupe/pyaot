import ssl

def exchange(version, host, trusted=True):
    server = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    server.load_cert_chain("certdata/keycert3.pem")
    server.set_alpn_protocols(["http/1.1", "h2"])
    client = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    if trusted:
        client.load_verify_locations("certdata/pycacert.pem")
    client.set_alpn_protocols(["h2", "http/1.1"])
    client.minimum_version = client.maximum_version = version
    ai, ao, bi, bo = [ssl.MemoryBIO() for _ in range(4)]
    a = client.wrap_bio(ai, ao, server_hostname=host)
    b = server.wrap_bio(bi, bo, server_side=True)
    def drive(operation):
        done = set()
        for i in range(80):
            for obj, out, dest in [(a, ao, bi), (b, bo, ai)]:
                if obj not in done:
                    try:
                        getattr(obj, operation)()
                        done.add(obj)
                    except ssl.SSLWantReadError:
                        pass
                if out.pending:
                    dest.write(out.read())
            if len(done) == 2:
                return
        raise AssertionError('too many turns')
    drive('do_handshake')
    print(a.version(), b.selected_alpn_protocol(), a.selected_alpn_protocol())
    print(a.getpeercert()['subjectAltName'], b.getpeercert(), len(a.get_verified_chain()), len(a.get_unverified_chain()))
    print(b.cipher() == a.cipher(), bool(a.get_channel_binding()), a.get_channel_binding() == b.get_channel_binding())
    payload = ('消息' * 3500).encode()
    print(a.write(memoryview(payload)))
    while ao.pending:
        bi.write(ao.read(2137))
    received = bytearray()
    while len(received) < len(payload):
        received.extend(b.read(4000))
    print(received == payload, b.pending())
    print(b.write(b'acknowledged'))
    ai.write(bo.read())
    out = bytearray(20)
    print(a.read(5, out), out[:5], a.pending(), a.read(32))
    drive("unwrap")
    print('closed')
for v in (ssl.TLSVersion.TLSv1_2, ssl.TLSVersion.TLSv1_3):
    exchange(v, 'localhost')
for name, trusted in [('mismatch.test', True), ('localhost', False)]:
    try:
        exchange(ssl.TLSVersion.TLSv1_3, name, trusted)
    except ssl.SSLCertVerificationError as exc:
        print(type(exc).__name__, exc.verify_code, exc.reason)
    else:
        raise AssertionError("certificate rejection required")
