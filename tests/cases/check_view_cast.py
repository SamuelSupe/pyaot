b = bytearray(range(16))
root = memoryview(b)
words = root.cast("H")
words[1] = 0xFF00
print(words.format, words.itemsize, words.tolist(), b)
matrix = root.cast("I", (2, 2))
print(matrix.shape, matrix.ndim, matrix.strides, matrix.f_contiguous, matrix.contiguous)
print(matrix.tolist(), matrix[1, -1], matrix.tobytes("F").hex())
matrix[0, 1] = 5
print(b.hex(), root[4:8] == b"\x05\x00\x00\x00")
r = words.toreadonly()
print(r.readonly, r[2])
try:
    r[0] = 5
except TypeError:
    print("readonly")
try:
    root[::2].cast("I")
except TypeError:
    print("non-contiguous")
print(root[::-1].tobytes().hex(), root[::2].tolist())
print(memoryview(b"A").cast("c", shape=[])[()])
