import codecs
import os
text='A开😀+\t\r\n+～x\\°-!𐀀'
for enc in ['utf-7','unicode-escape','raw-unicode-escape']:
    source = text if enc!='raw-unicode-escape' else text.replace('\\','*')
    data=source.encode(enc)
    print(enc,data,data.decode(enc)==source)
    dec=codecs.getincrementaldecoder(enc)()
    print(''.join(dec.decode(bytes([b])) for b in data)+dec.decode(b'',True)==source)
    with open('stream.test','wb') as f:
        f.write(data)
    with open('stream.test',encoding=enc) as f:
        print(repr(f.read(1)),repr(f.readline()),repr(f.read(3)),repr(f.read()))
    os.remove('stream.test')
for data in [b'+',b'++',b'++-',b'+AAB-',b'+aabc-',b'+2AA-',b'+AAA',b'+AKM!',b'+aa!',b'+\xff',b'+---',b'\xff',b'+ADs/ab-']:
    try:
        print(data,ascii(data.decode('utf7')),codecs.utf_7_decode(data,'strict',False)[1])
    except UnicodeDecodeError as e:
        print(data,e.start,e.end,e.reason,ascii(data.decode('utf7','replace')))
for s in ['é+z','⛺é\\A','é~📜\t','é!','é/','é-','é+', '+é','\ud800+']:
    print(ascii(s),s.encode('utf-7'))
