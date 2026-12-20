import io, bz2, lzma
from compression import zstd
data = bytes(range(251))*1377
for m in (bz2, lzma, zstd):
    class Forward(io.BytesIO):
        def seekable(self): return False
    with m.open(Forward(m.compress(data)), 'rb') as f:
        assert f.read(1) == data[:1]
        print(f.seekable())
        try: f.seek(0)
        except io.UnsupportedOperation: print('blocked')
        else: raise AssertionError
    stream = io.BytesIO(m.compress(data))
    stream.tag = 'source'
    stream.seekable = lambda: False
    with m.open(stream, 'rb') as f:
        print(stream.tag, f.seekable())
        try: f.read(0.0)
        except TypeError: pass
        else: raise AssertionError
        got = bytearray()
        while True:
            n = 271 if len(got) % 3 else 191
            buf = bytearray(n)
            used = f.readinto(buf)
            if not used: break
            got.extend(buf[:used])
        print(len(got), got == data)

