import marshal, io, sys
print(marshal.version)
x = (1 << 521) + 31
for v in range(marshal.version + 1):
    s = io.BytesIO()
    data = [True, False, None, StopIteration, ..., -2**31, 2**31, x, -x, 1.5, 1e-300, -0.0, 3+4j,
            "A\ud800🦊", b"\x00\xff", {"z": [42]}, (23, b""), set([2, 3]), frozenset((4, 5))]
    n = marshal.dump(data, s, v)
    s.write(b"#")
    marshal.dump(bytearray(b"done"), s, v)
    s.seek(0)
    print(v, marshal.load(s) == data, s.tell() == n, s.read(1), marshal.load(s), s.read())
for obj, version in ((slice(2, 6, 3), 5), (frozendict({1: 2}), 6)):
    print(marshal.loads(marshal.dumps(obj, version)) == obj)
    try:
        marshal.dumps(obj, version - 1)
    except ValueError as e:
        print(type(e).__name__)
print(marshal.loads(b"i\x2a\x00\x00\x00trailing"))
for b in (b"", b"\xe7", b"r\x00\x00\x00\x00", b"l\x01\x00\x00\x00\x00\x00", b"s\xff\xff\xff\xff"):
    try:
        print(marshal.loads(b))
    except Exception as e:
        print(type(e).__name__)

