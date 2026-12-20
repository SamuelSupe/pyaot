class Source:
    def __init__(self, change):
        self.change = change
    def __buffer__(self, flags):
        self.change()
        return memoryview(b'x')

for op in ('find', 'index', 'rfind', 'split', 'rsplit', 'count'):
    dest = bytearray(b'xys')
    try:
        getattr(dest, op)(Source(dest.clear))
    except BufferError:
        print(op, dest.take_bytes())
items = [b'a', Source(lambda: items.__setitem__(1, b'z')), b'c']
print(b'-'.join(items), items)
dest = bytearray(b'xy')
dest.extend(Source(lambda: dest.extend(b'z')))
print(dest)
dest[::2] = b''
print(dest)
try:
    dest.__init__([1, 2, 300])
except ValueError:
    print(dest)
class B(bytearray):
    def __getitem__(self, k):
        raise AssertionError
print(list(B(b'123')))
