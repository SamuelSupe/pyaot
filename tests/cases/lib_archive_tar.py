import tarfile,io
for mode in ['w','w:gz']:
    data=io.BytesIO()
    with tarfile.open(mode=mode,fileobj=data) as t:
        for key in ('dir/hello','目录/日志.txt','a'*180):
            info=tarfile.TarInfo(key)
            info.size=6
            t.addfile(info,io.BytesIO(b'hello\n'))
    data.seek(0)
    with tarfile.open(mode='r:*',fileobj=data) as t:
        print([(len(n), t.getmember(n).size) for n in t.getnames()])
        print(t.extractfile('目录/日志.txt').read())
        print(t.extractfile('dir/hello').readline())
