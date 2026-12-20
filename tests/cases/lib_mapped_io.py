import io, mmap, os, re, struct, tempfile
with tempfile.TemporaryFile() as f:
    f.write(b'abcd' * 4096)
    f.flush()
    with mmap.mmap(f.fileno(), 0) as data:
        view = memoryview(data)
        print(view.obj is data, view.format, view.nbytes, view.readonly)
        section = view[2:10]
        view.release()
        for operation in [data.close, lambda: data.resize(100)]:
            try:
                operation()
            except BufferError as exc:
                print(type(exc).__name__, data.closed)
        section[::2] = b'WXYZ'
        print(bytes(section), data[:10])
        section.release()
        struct.pack_into('>I', data, 4, 0x12345678)
        print(struct.unpack_from('>I', data, 4), re.search(b'WX?', data).span())
        io.BytesIO(b'hello\n!').readinto(data)
        print(data.readline(), data.tell(), data.find(b'!'))
        data.flush()
        f.seek(0)
        print(f.read(7))
        with mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_COPY) as copy:
            copy[0:5] = b'world'
            print(copy[:5], data[:5])
        with mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as source:
            with memoryview(source) as read:
                print(read.readonly, read[1:7:2].tobytes())
                try:
                    read[0] = 7
                except TypeError as exc:
                    print(type(exc).__name__)
        data.resize(128)
        print(len(data), data.size(), data.closed)
    print(data.closed)
with mmap.mmap(-1, 3*65536) as data:
    data[65534:65539] = b'split'
    data[131069:131074] = b'split'
    print(data.find(b'split'), data.rfind(b'split'))
    print(list(data[0:1]), next(iter(data)), data[:3])

with mmap.mmap(-1, mmap.PAGESIZE, flags=mmap.MAP_PRIVATE | mmap.MAP_STACK
               | mmap.MAP_DENYWRITE | mmap.MAP_EXECUTABLE) as data:
    data[:3] = b'abc'
    print(data[:3])
with mmap.mmap(-1, mmap.PAGESIZE, flags=mmap.MAP_SHARED) as data:
    data[:3] = b'abc'
    print(data.madvise(mmap.MADV_REMOVE), data[:3])
