import gzip, io
s = 'AOT, 中文\n'.encode()*137
a=gzip.compress(s,mtime=0)
b=gzip.compress(b'end',compresslevel=1,mtime=1357)
print(a[:4],a[4:8],gzip.decompress(a)==s,gzip.decompress(a+b'\0\0'+b)==s+b'end')
for data in [b'not gzip',a[:-1],a[:-8]+b'xxxxxxxx']:
    try: gzip.decompress(data)
    except Exception as e: print(type(e).__name__)
f=io.BytesIO()
with gzip.GzipFile(fileobj=f,mode='wb',mtime=1234,filename='dir/a.log') as w:
    print(w.write(s[:13]))
    w.flush()
    print(w.write(s[13:]))
print(f.closed,gzip.decompress(f.getvalue())==s)
f.seek(0)
with gzip.GzipFile(fileobj=f) as r:
    print(r.readline(),r.mtime,r.tell(),r.read(2),r.read(0))
    print(r.seek(0),r.read()==s,r.read())
print(f.closed)
with gzip.open("report.gz", "wt", encoding="utf-8", newline="\n") as w:
    w.write('雪\n')
    w.writelines(['alpha\n','beta\n'])
with gzip.open("report.gz", "rt", encoding="utf-8") as r:
    print(list(r))
import os
os.remove("report.gz")
