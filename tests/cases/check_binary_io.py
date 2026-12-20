from pathlib import Path
import io

p = Path('buffer.bin')
with open(p, 'w+b') as stream:
    stream.writelines([b'ab', b'cd', b'ef'])
    print(stream.tell(), stream.seek(1))
    data = bytearray(3)
    print(stream.readinto(data), data)
    print(stream.write(bytearray(b'XY')))
    print(stream.seek(-3, 2), stream.read())
    print(stream.truncate(5), stream.seek(0), stream.read())
with io.BytesIO(p.read_bytes()) as stream:
    print(stream.read(1), stream.readline())
    stream.seek(1)
    print(stream.write(bytearray(b'abc')), stream.getvalue())
    print(stream.truncate(3), stream.getvalue())
with p.open('rb') as f:
    try:
        f.write(b"x")
    except io.UnsupportedOperation as e:
        print(isinstance(e, OSError), isinstance(e, ValueError))
print(p.read_bytes())
