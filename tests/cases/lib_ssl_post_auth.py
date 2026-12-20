import ssl

certs = "certdata/"
def pair(enabled):
    client = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    server = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    for ctx, filename in [(client, 'keycert4.pem'), (server, 'keycert3.pem')]:
        ctx.load_verify_locations(certs + 'pycacert.pem')
        ctx.load_cert_chain(certs + filename)
        ctx.minimum_version = ssl.TLSVersion.TLSv1_3
        assert ctx.post_handshake_auth is False
    client.post_handshake_auth = enabled
    server.post_handshake_auth = True
    server.verify_mode = ssl.CERT_REQUIRED
    ci, co, si, so = (ssl.MemoryBIO() for _ in range(4))
    c = client.wrap_bio(ci, co, server_hostname='localhost')
    s = server.wrap_bio(si, so, server_side=True)
    def pump():
        if co.pending:
            si.write(co.read())
        if so.pending:
            ci.write(so.read())
    complete = set()
    for _ in range(20):
        for peer in (c, s):
            if peer not in complete:
                try:
                    peer.do_handshake()
                    complete.add(peer)
                except ssl.SSLWantReadError:
                    pass
            pump()
        if len(complete) == 2:
            break
    assert len(complete) == 2 and s.getpeercert() is None
    try:
        s.verify_client_post_handshake()
    except ssl.SSLError:
        assert not enabled
        print('not advertised')
        return
    assert enabled
    s.write(b'request')
    pump()
    print(c.read(32))
    c.write(b'ack')
    pump()
    print(s.read(32), s.getpeercert()['subjectAltName'])

print(ssl.HAS_PHA)
pair(False)
pair(True)
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
ctx.load_verify_locations(certs + 'pycacert.pem')
ctx.load_verify_locations(certs + 'keycert3.pem')
print(ctx.cert_store_stats(), len(ctx.get_ca_certs(True)))
ctx.set_ciphers('ECDHE-RSA-AES256-GCM-SHA384')
print([info for info in ctx.get_ciphers() if info['protocol'] == 'TLSv1.2'])
