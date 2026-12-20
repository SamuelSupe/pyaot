from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED, ZIP_STORED, is_zipfile, BadZipFile
from io import BytesIO
import os
for method in (ZIP_STORED,ZIP_DEFLATED):
    buf=BytesIO()
    with ZipFile(buf,'w',compression=method) as z:
        z.writestr('a/b.txt','abc\nxyz')
        z.writestr('目录/文件','中文')
        z.comment=b'comment'
        with z.open('data.bin','w') as f:
            f.write(bytes(range(256))*8)
    print(buf.closed,is_zipfile(buf))
    with ZipFile(buf,'r') as z:
        print(z.namelist(),z.comment,z.testzip(),z.getinfo('a/b.txt').file_size)
        print(z.read('目录/文件').decode(),z.read('data.bin')[:4])
        with z.open('a/b.txt') as f:
            print(f.readline(),f.seek(2),f.read())
    with ZipFile(buf,'a') as z:
        z.writestr('ext',b'!')
    with ZipFile(buf) as z:
        print(z.read('ext'),len(z.infolist()))
try:ZipFile(BytesIO(b'no'))
except BadZipFile as exc:print(type(exc).__name__)
