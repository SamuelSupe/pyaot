import base64, binascii, codecs
for func, raw in (
    (binascii.a2b_base64, [b"a", b"abcd=", b"a=b", b"ab=c", b"ab==c=", b"=abcd", b"a*b", b"AA=="]),
    (binascii.a2b_base32, [b"A=", b"MFRA======", b"M=======FRGGZDF", b"AB======"]),
):
    for s in raw:
        for options in ({"canonical": True}, {"ignorechars": b"="}, {"padded": False}):
            if func is binascii.a2b_base64: options['strict_mode'] = True
            try: print(func(s, **options))
            except binascii.Error as e: print(str(e))
for func,data in ((binascii.a2b_base85,b"|NsC0~"),(binascii.a2b_ascii85,b"!z"),(binascii.a2b_uu,b""),(binascii.b2a_hex,memoryview(b'abc')[::2])):
    try: print(func(data))
    except Exception as e: print(type(e).__name__)
raw = bytes(range(256))
escaped, n = codecs.escape_encode(raw)
print(n, len(escaped), codecs.escape_decode(escaped) == (raw, len(escaped)))
for errors in ("ignore", "replace", "strict"):
    try: print(codecs.escape_decode(br'[\x1]\x\102',errors))
    except Exception as e: print(type(e).__name__)

