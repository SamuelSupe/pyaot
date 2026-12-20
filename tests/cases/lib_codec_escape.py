import codecs, sys
a=''.join(['alpha', 'beta'])
b='alpha-beta'.replace('-','')
print(sys.intern(a) is sys.intern(b))
for name in ['raw_unicode_escape','unicode_escape']:
    text=''.join(chr(c) for c in range(256))+'京😀 Σ'
    encoded=text.encode(name)
    print(name,encoded[:20],encoded[-24:],encoded.decode(name)==text)
    print(codecs.lookup(name).name)
    data=br'\\u0061\\\u4E2D\U0001F642 \x4f\n \N{SNOWMAN}'
    decoded=data.decode(name)
    print(repr(decoded))
    for split in range(len(data)+1):
        dec=codecs.getincrementaldecoder(name)()
        assert dec.decode(data[:split])+dec.decode(data[split:],True)==decoded, split
    for s in (br'ab\u01',br'abc\U00110000',br'\N{QQQ}', br'\x1z',b'last\\'):
        try:print(repr(s.decode(name)))
        except UnicodeDecodeError as e:print(e.encoding,e.start,e.end,e.reason,repr(s.decode(name,'replace')))
print(br'\0\a\b\377\f\r\t\v'.decode('unicode_escape').encode('unicode_escape'))

