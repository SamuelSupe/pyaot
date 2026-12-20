from array import array
from io import BytesIO
a = array("h", [-1, 0, 256])
with memoryview(a) as v:
    print(v.format, v.itemsize, v.nbytes, v.tolist(), v.obj is a)
    v[1] = -7
    a[-1] = 129
    print(a, v.tolist(), a.tobytes().hex())
    try: a.append(4)
    except BufferError: print("fixed")
a.append(-9)
a.insert(-1, 2)
a.byteswap()
print(a.tobytes().hex())
a.byteswap()
print(a[::-1], list(a), a.pop())
f = BytesIO()
a.tofile(f)
f.seek(0)
b = array("h")
b.fromfile(f, len(a))
print(b == a, b.tolist(), bytes(a).hex())
print(array("w", "中ab🙂").tounicode())
for code in ("e", "f", "d", "Zf", "Zd"):
    a = array(code, [1.5, -2.25])
    print(a, a.itemsize, a.tobytes().hex())
