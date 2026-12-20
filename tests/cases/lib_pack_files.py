import io, bz2, lzma, compression.zstd as z
for m in [bz2, lzma, z]:
    stream = io.BytesIO()
    with m.open(stream,'wt', encoding='utf8') as f:
        f.write("first\n")
        f.writelines(['大小\n','end\n'])
    print(m.__name__, stream.closed)
    stream.seek(0)
    with m.open(stream,'rb') as f:
        print(f.readline(), f.tell(), f.read(6).decode(), f.seek(-4, 2), f.read())
        f.seek(0)
        dest = bytearray(4)
        print(f.readinto(dest), dest)

