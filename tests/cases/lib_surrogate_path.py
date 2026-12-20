import os, pathlib
raw=b'data_\x80\xff\xc3\xa9.bin'
name=os.fsdecode(raw)
print(ascii(name),os.fsencode(name)==raw)
with open(name,'wb') as stream:
    print(ascii(stream.name))
    stream.write(b'a\xff\xed\xa0\x82 \xe4\xb8\xad\n')
print(os.listdir(b'.'),[ascii(x) for x in os.listdir('.')])
p=pathlib.Path(name)
print(p.is_file(),p.read_bytes())
with open(raw,'r',encoding='utf8',errors='surrogateescape') as stream:
    print(ascii(stream.readline()))
with open(name,'r',encoding='utf8',errors='surrogateescape') as stream:
    print(ascii(stream.read()))
p.unlink()
print(os.listdir('.'))

