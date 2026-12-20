import codecs
for name in ['utf8','utf-8-sig','utf-16','utf-16-le','utf-16-be','utf-32','utf-32-le','utf-32-be']:
    text = 'A😀开\x00B'
    b = text.encode(name)
    d = codecs.getincrementaldecoder(name)()
    got = ''.join(d.decode(bytes([i])) for i in b)+d.decode(b'',True)
    e = codecs.getincrementalencoder(name)()
    raw = b''.join(e.encode(c) for c in text)+e.encode('',True)
    print(codecs.lookup(name).name,got==text,raw==b,d.getstate(),e.getstate())
print(list(codecs.iterdecode([b'ab\xe4', b'\xb8',b'\xadcd'],'utf8')))
print(list(codecs.iterencode(['a','b','c'],'utf-8-sig')))
print(codecs.lookup('latin-1').name,codecs.lookup('ASCII').name)
print(codecs.encode('Hey世界','rot13'),codecs.encode(b'hey','hex'),codecs.decode(b'6162','hex'))
print(codecs.utf_8_decode(b'x\xe5\x8d'),codecs.utf_8_encode('中'))
def find(key):
    if key=='double-text':
        return codecs.CodecInfo(lambda o,*args: (o*2+str(args),len(o)), lambda o,*args:(o[::2],len(o)),name=key)
codecs.register(find)
print(codecs.encode('A', 'double-text'),codecs.encode('A','double-text','strict'))
codecs.unregister(find)
try: codecs.lookup('double-text')
except LookupError: print('unregistered')
