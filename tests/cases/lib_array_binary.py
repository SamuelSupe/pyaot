from array import array
import io, pickle

for code, values in (('b', [-128, 0, 127]), ('I', [0, 2**32-1]),
                     ('d', [1.25, -0.0, 3.75]), ('w', list("中🙂"))):
    a = array(code, values)
    b = array(code)
    b.fromfile(io.BytesIO(a.tobytes()), len(a))
    print(b.typecode, b.itemsize, b.tolist(), b == a)
    it = iter(b)
    next(it)
    for protocol in (0, 2, 3, 5):
        copy, tail = pickle.loads(pickle.dumps((b, it), protocol))
        print(protocol, copy == b, list(tail))
    b.byteswap()
    b.byteswap()
    print(a.tobytes() == b.tobytes())

data = array('i', [0, 0, 0])
print(io.BytesIO(b'abcdefghi').readinto(data), data.tobytes())
with memoryview(data) as v:
    try:
        data.append(1)
    except BufferError:
        print('exported', v.nbytes)
data.append(1)
print(len(data))
