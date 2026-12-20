"""Large requests must fail normally without changing live buffers."""
import sys

n = sys.maxsize

def attempt(f):
    try:
        f()
    except (MemoryError, BufferError, OverflowError) as exc:
        print(type(exc).__name__)
    else:
        raise AssertionError("impossible allocation succeeded")

for original in (b"", b"abc" * 300):
    b = bytearray(original)
    for length in [n, n - 4095, n + 1]:
        attempt(lambda: b.resize(length))
        print(len(b), bytes(b) == original)
    with memoryview(b):
        attempt(lambda: b.resize(n))
    b.extend(b"z")
    print(b == original + b"z")
for f in (lambda: bytearray(n), lambda: bytes(n), lambda: b"x" * n,
          lambda: "x" * n, lambda: (1).to_bytes(n),
          lambda: bytes(n-32), lambda: bytes(n-33), lambda: (1).to_bytes(n-33),
          lambda: b"xx" * n, lambda: "xx" * n, lambda: [42] * n):
    attempt(f)
