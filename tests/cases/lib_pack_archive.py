import io, zipfile, tarfile
src = b'hello\x00' * 6000
for codec in [zipfile.ZIP_BZIP2, zipfile.ZIP_LZMA, zipfile.ZIP_ZSTANDARD]:
    stream = io.BytesIO()
    with zipfile.ZipFile(stream, 'w', compression=codec) as z:
        z.writestr('demo/file', src)
    with zipfile.ZipFile(stream) as z:
        print(z.testzip(), z.getinfo('demo/file').compress_type, z.read('demo/file') == src)
for codec in ['bz2','xz','zst']:
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream,mode='w:'+codec) as t:
        f = tarfile.TarInfo('payload')
        f.size = len(src)
        t.addfile(f, io.BytesIO(src))
    stream.seek(0)
    with tarfile.open(fileobj=stream,mode='r:*') as t:
        print(codec, t.getnames(), t.extractfile('payload').read() == src)

