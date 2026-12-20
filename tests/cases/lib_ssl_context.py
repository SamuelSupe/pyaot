import ssl, _ssl
print(ssl.HAS_ALPN, ssl.HAS_TLSv1_2, ssl.HAS_TLSv1_3, len(ssl.RAND_bytes(32)))
print(ssl.Purpose.SERVER_AUTH.oid, ssl.Purpose.CLIENT_AUTH.nid)
ctx = ssl.create_default_context(cafile='certdata/pycacert.pem')
print(ctx.protocol.name, ctx.check_hostname, ctx.verify_mode.name)
print(ctx.minimum_version.name, ctx.maximum_version.name)
print(int(ctx.verify_flags), ctx.hostname_checks_common_name)
print(ctx.cert_store_stats(), len(ctx.get_ca_certs(True)))
ca = ctx.get_ca_certs(True)[0]
print(ssl.PEM_cert_to_DER_cert(ssl.DER_cert_to_PEM_cert(ca)) == ca)
ctx.load_verify_locations(cadata=ca)
print(len(ctx.get_ca_certs()))
print(sorted(_ssl._test_decode_cert('certdata/keycert3.pem').items()))
try:
    ctx.verify_mode = ssl.CERT_NONE
except ValueError as e:
    print(type(e).__name__)
try:
    ctx.wrap_bio(ssl.MemoryBIO(), ssl.MemoryBIO())
except ValueError as e:
    print(str(e))
try:
    ctx.set_alpn_protocols([''])
except ssl.SSLError:
    print('invalid alpn')
print(ctx.check_hostname)
buf = ssl.MemoryBIO()
print(buf.write(b'abcdef'), buf.read(2), buf.pending)
buf.write_eof()
print(buf.eof, buf.read(), buf.eof)
try:
    buf.write(b'fail')
except ssl.SSLError:
    print('write after EOF')
