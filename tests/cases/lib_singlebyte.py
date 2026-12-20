import codecs
from hashlib import sha256
table=bytes(range(256))
for codec in 'cp037 cp1006 cp1026 cp1125 cp1140 cp1250 cp1251 cp1252 cp1253 cp1254 cp1255 cp1256 cp1257 cp1258 cp273 cp424 cp437 cp500 cp720 cp737 cp775 cp850 cp852 cp855 cp856 cp857 cp858 cp860 cp861 cp862 cp863 cp864 cp865 cp866 cp869 cp874 cp875 hp-roman8 iso8859-10 iso8859-11 iso8859-13 iso8859-14 iso8859-15 iso8859-16 iso8859-2 iso8859-3 iso8859-4 iso8859-5 iso8859-6 iso8859-7 iso8859-8 iso8859-9 koi8-r koi8-t koi8-u kz1048 mac-arabic mac-croatian mac-cyrillic mac-farsi mac-greek mac-iceland mac-latin2 mac-roman mac-romanian mac-turkish palmos ptcp154 tis-620'.split():
    s=table.decode(codec,errors='replace')
    again=s.encode(codec,errors='replace')
    print(codecs.lookup(codec).name,sha256(s.encode()).hexdigest()[:16],sha256(again).hexdigest()[:16])
for codec in ('windows-1252','IBM437','latin2','latin9','koi8-r','MacRoman','cp1251'):
    print(codec,'中文 München €'.encode(codec,'replace').hex())
for bad in ('ascii','cp1252','cp437','gb2312'):
    try: 'A🙂🙃y'.encode(bad)
    except UnicodeEncodeError as e: print(e.encoding,e.start,e.end,e.reason)
    print('ü🙂\u0378'.encode(bad,'namereplace'))
try: b'\x81'.decode('cp1252')
except UnicodeDecodeError as e: print(e.encoding,e.start,e.end,e.reason)

