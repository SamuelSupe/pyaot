import struct
from operator import length_hint
from warnings import catch_warnings, simplefilter
b = bytearray(b"ABCDEFGH")
class Index:
    def __index__(self):
        try: b.extend(b"more")
        except Exception as exc: print(type(exc).__name__)
        return 1
struct.pack_into('!I', b, Index(), Index())
print(struct.unpack_from('!I', b, Index()), b)
s = struct.Struct(">BB")
it = s.iter_unpack(b)
print(length_hint(it), next(it), length_hint(it))
b[2:4] = b'XZ'
print(list(it), length_hint(it))
b.clear()
with catch_warnings(record=True) as caught:
    simplefilter("always")
    s.__init__("<I")
    for fmt in ("?", "☁", "$"):
        try: s.__init__(fmt)
        except Exception as exc: print(type(exc).__name__, s.format)
    print([item.category.__name__ for item in caught])
class Header(struct.Struct):
    def __new__(cls, *args):
        return super().__new__(cls, ">HI")
print(Header(33).pack(33,42))
for offset in (-9,-1,2**63-1):
    try: struct.unpack_from("4s", b"test", offset)
    except struct.error as exc: print(str(exc))

