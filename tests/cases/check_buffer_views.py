from io import BytesIO
from hashlib import sha256
b = bytearray(range(8))
a = memoryview(b)
print(a.obj is b, a.readonly, a.shape, a.strides, a.nbytes, a.c_contiguous)
child = a[1::2]
child[1] = 87
print(child.tolist(), b, a.hex(":", -2), child.tobytes(), child.strides)
try:
    b.append(42)
except BufferError:
    print("pinned")
a.release()
try:
    print(a.nbytes)
except ValueError:
    print("released")
child[::-1] = b"WXYZ"
print(b, child.tolist())
try:
    b.clear()
except BufferError:
    print("child keeps pin")
child.release()
b += b"!"
print(b)
with memoryview(b"hello world") as view:
    print(view.count(108), view.index(119), hash(view) == hash(b"hello world"), view == b"hello world")
    print(sha256(view).hexdigest())
stream = BytesIO(b"old")
v = stream.getbuffer()
v[:] = b"new"
try:
    stream.close()
except BufferError:
    print(stream.getvalue())
v.release()
stream.close()
print(stream.closed)
src = BytesIO(b"xy")
print(src.readinto(memoryview(b)[2:4]), b)

