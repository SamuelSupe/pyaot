import codecs,os
def handler(e):
    return ('[?]',e.end)
codecs.register_error('file-fix',handler)
with open('custom-text.dat','w',encoding='ascii',errors='file-fix') as stream:
    print(stream.write('A中B\nz\n'))
with open('custom-text.dat','rb') as stream:
    print(stream.read())
with open('custom-text.dat','wb') as stream:
    stream.write(b'a\xffb\r\nc\n')
with open('custom-text.dat',encoding='utf-8',errors='file-fix') as stream:
    print(stream.readline(),repr(stream.read()))
os.remove('custom-text.dat')
