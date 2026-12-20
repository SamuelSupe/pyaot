import os,tempfile,shutil
from pathlib import Path
with tempfile.TemporaryDirectory(dir='.') as tmp:
    base = Path(tmp)
    d = base/'src'
    d.mkdir()
    (d/'file').write_text('hello')
    (d/'nested').mkdir()
    (d/'nested'/'second').write_bytes(b'abc')
    dest=base/'copy'
    shutil.copytree(d,dest)
    print((dest/'file').read_text(),(dest/'nested'/'second').read_bytes())
    print([sorted(items) for _,dirs,items in os.walk(dest)])
    shutil.move(dest/'file',dest/'renamed')
    print((dest/'renamed').is_file(),shutil.disk_usage(base).total>0)
    with tempfile.NamedTemporaryFile(mode='w+',encoding='utf-8',dir=tmp) as f:
        f.write('想象力')
        f.seek(0)
        name=f.name
        print(f.read(),os.path.isfile(name))
    print(os.path.exists(name))
    fd,filename=tempfile.mkstemp(dir=tmp,suffix='.txt')
    os.write(fd,b"line")
    os.close(fd)
    print(Path(filename).read_text(),filename.endswith('.txt'))
print(base.exists())
with tempfile.SpooledTemporaryFile(max_size=3) as f:
    f.write(b"stream")
    f.seek(0)
    print(f.read())
