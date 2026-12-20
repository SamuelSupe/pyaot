import hashlib
from _blake2 import blake2b, blake2s

for constructor, offset in [(blake2b, 2**64 - 1), (blake2s, 2**48 - 1)]:
    name = constructor.__name__
    options = dict(key=bytearray(b"example"), person=b"test", salt=memoryview(b"salt"),
                   digest_size=23, fanout=4, depth=3, leaf_size=2048,
                   node_offset=offset, node_depth=1, inner_size=17, last_node=True)
    h = constructor(memoryview(b"input"), **options)
    first = h.copy()
    h.update(b"-end")
    print(name, h.block_size, h.digest_size, h.hexdigest(), first.hexdigest())
    print(hashlib.new(name, b"input-end", **options).digest() == h.digest())
    for option in ({"digest_size": 0}, {"fanout": -1}, {"depth": 0},
                   {"node_offset": offset + 1}, {"leaf_size": 2**32},
                   {"node_depth": 256}, {"inner_size": constructor.MAX_DIGEST_SIZE + 1},
                   {"key": b"x" * (constructor.MAX_KEY_SIZE + 1)},
                   {"salt": b"x" * (constructor.SALT_SIZE + 1)},
                   {"person": "abc"}, {"unexpected": True}):
        try:
            constructor(**option)
        except Exception as exc:
            print(next(iter(option)), type(exc).__name__)
for name in ("md5", "sha1", "sha224", "sha384", "sha512", "sha3_256", "shake_256"):
    h = hashlib.new(name, b"a")
    copied = h.copy()
    copied.update(memoryview(b"b"))
    args = (19,) if name.startswith("shake") else ()
    print(name, h.digest_size, h.block_size, h.digest(*args) != copied.digest(*args))
