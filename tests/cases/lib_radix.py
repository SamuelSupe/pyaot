import binascii as b
import base64 as e

data = bytes(range(256)) + "雪".encode()
for enc, dec in [(e.b64encode,e.b64decode), (e.b32encode,e.b32decode),
                 (e.b32hexencode, e.b32hexdecode), (e.b16encode,e.b16decode),
                 (e.a85encode,e.a85decode), (e.b85encode,e.b85decode),
                 (e.z85encode,e.z85decode), (e.urlsafe_b64encode,e.urlsafe_b64decode)]:
    for n in [*range(11),len(data)]:
        coded = enc(memoryview(data)[:n])
        assert dec(coded) == data[:n]
    print(enc.__name__, len(coded), coded[:12], coded[-12:])
print(e.b64encode(data[:20], wrapcol=7,padded=False), e.b32encode(data[9:37],wrapcol=19))
print(e.b64decode(" YW-Jj ",ignorechars=b" -"))
print(e.urlsafe_b64encode(b"\xfb\xef\xff\xee",padded=False))
print(e.a85encode(b"    \0\0\0\0\0abc ", foldspaces=True, adobe=True,wrapcol=6))
print(e.b64decode(e.b64encode(data[:11],altchars=b"-_",padded=False),altchars=b"-_",padded=False))
print(e.b32decode(e.b32encode(data[:7]).lower(),casefold=True))
for f,arg,opts in [(e.b64decode,b'YQ=',{}), (e.b64decode,'YQ==!',dict(validate=True)),
                   (e.b64decode,'YR==',dict(canonical=True)), (e.b32decode,b'a',{}),
                   (e.a85decode,b'xyz',{}), (b.unhexlify,'000',{}), (e.b85decode,b'~'*5,{})]:
    try: f(arg, **opts)
    except b.Error as ex: print(isinstance(ex, ValueError),type(ex).__name__)
    else: print('unexpected acceptance')
print(e.encodebytes(data[:96]))
print(b.hexlify(data[:7], "-", -2), b.unhexlify("00 11 aa ff",ignorechars=b" "))
