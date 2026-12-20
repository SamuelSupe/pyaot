import io, pickle

class Text(io.StringIO):
    pass

class Bytes(io.BytesIO):
    pass

for f in (Text('a\r\nb\rc\n', newline=None), Bytes(b'\x00abc')):
    f.tag = ['state']
    f.seek(12)
    for version in (2, 4, 5):
        c = pickle.loads(pickle.dumps(f, version))
        print(type(c).__name__, c.tell(), c.tag, c.getvalue(), c.tag is f.tag)
    f.close()
    f.__init__()
    print(f.closed, None if f.closed else (f.getvalue(), f.tell()))
    if f.closed:
        f.__init__(b'new')
        print(f.read())

b = Bytes(b'abc')
class Acquire:
    def __index__(self):
        self.lease = b.getbuffer()
        return 1

size = Acquire()
try:
    b.truncate(size)
except BufferError:
    print('busy', b.getvalue())
size.lease.release()
print(b.truncate(1), b.getvalue())

class Close:
    def __index__(self):
        b.close()
        return 1

try:
    b.read(Close())
except ValueError:
    print('closed', b.closed)
