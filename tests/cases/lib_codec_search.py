import codecs
def find(key):
    if key != 'x-mirror':
        return None
    def enc(data,*errors):
        print(type(data).__name__, errors)
        return data[::-1].encode('utf8'),len(data)
    def dec(data,*errors):
        print(type(data).__name__, errors)
        return bytes(data).decode('utf8')[::-1],len(data)
    return codecs.CodecInfo(enc,dec,name=key)
codecs.register(find)
print('abc'.encode('X Mirror'),bytes('one','x-mirror','strict'))
print(b'zyx'.decode('x-mirror'),str(bytearray(b'hi'),'x-mirror','custom'))
codecs.unregister(find)
for name in ('x-mirror','hex','ROT13'):
    try:print('abc'.encode(name))
    except LookupError as exc: print(name,type(exc).__name__)
