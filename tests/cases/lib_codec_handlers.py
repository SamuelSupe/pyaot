import codecs
seen=[]
def record(e):
    seen.append((e.encoding,e.start,e.end,e.reason))
    return ('<bad>',e.end)
codecs.register_error('record',record)
for enc in ['ascii','latin-1','cp1252','gbk','utf-8','utf-8-sig','utf-16','utf-32-be']:
    s='A😀\ud800\ud801B\udfff'
    result=s.encode(enc,'record')
    print(enc,result==bytes(s,enc,'record'),result==bytearray(s,enc,'record'),result,seen[:len(seen)//3])
    seen.clear()
for data,enc in [(b'ab\xffx\xc3d','utf-8'),(b'\xef\xbb\xbfxy\xec','utf-8-sig'),
        (b'\xff\xfeA\x00\xff\xdcB\x00','utf-16'),(b'\x81\x00\xff','cp1252'),(b'x\xffy','ascii')]:
    value=data.decode(enc,'record')
    print(value,str(memoryview(data),encoding=enc,errors='record')==value,seen[:len(seen)//2])
    seen.clear()
codecs.register_error('skip',lambda e:('!',-1))
print(b'ab\xff__X'.decode('ascii','skip'))
codecs.register_error('raw',lambda e:(b'\xff',e.end))
print('a😂b'.encode('ascii','raw'))
def change(e):
    e.object=b'prefix/revised'
    return '!',7
codecs.register_error('rewrite',change)
print(b'abc\xffz'.decode('utf8','rewrite'))
