import codecs

def replace(exc):
    print(type(exc).__name__,exc.encoding,exc.start,exc.end,exc.reason)
    return ('ok', exc.end)

codecs.register_error('translit',replace)
for name, good in [('iso2022_jp','文字'), ('iso2022_kr','한국'), ('hz','汉语'), ('euc_jp','日本')]:
    e = codecs.getincrementalencoder(name)('translit')
    chunks = [e.encode(good[0]), e.encode(good[1]+'😃'+good), e.encode('',True)]
    print(name,chunks,b''.join(chunks).decode(name))
    wire = good.encode(name)
    d = codecs.getincrementaldecoder(name)('translit')
    print(d.decode(wire[:1]),d.decode(wire[1:]+b'\xff'+wire,True))
    raw = b'ab\x1b$!B\x1b\xff\x80'
    for policy in ('ignore','backslashreplace','replace'):
        print(repr(raw.decode(name,policy)))
