import struct
from inspect import BufferFlags
events = []
class Exporter:
    def __init__(self): self.data = bytearray(b"012345")
    def __buffer__(self, flags):
        events.append(("acquire", int(flags)))
        self.active = memoryview(self.data)
        return self.active
    def __release_buffer__(self, view):
        events.append(("release", view is self.active, view.tobytes()))
        self.active = None

b = Exporter()
m = memoryview(b)
print(m is b.active, type(m.obj).__name__, m.tolist())
child = m[1:5].cast("H")
m.release()
print(events, child.nbytes)
try: b.data.append(7)
except Exception as e: print(type(e).__name__)
child.release()
b.data.append(88)
print(events)
struct.pack_into(">H", b, 1, 513)
print(struct.unpack_from("<I", b, offset=1), bytes(b))
with memoryview._from_flags(b, BufferFlags.WRITABLE) as m:
    m[0] = ord('A')
print(events, b.data)
class Limited(bytearray):
    def __release_buffer__(self, m):
        self.saved = m
        try: m.toreadonly()
        except Exception as e: events.append(type(e).__name__)
        super().__release_buffer__(m)
x = Limited(b'abc')
with memoryview(x) as m: print(m.tobytes())
x.clear()
try: print(x.saved.tobytes())
except Exception as e: print(type(e).__name__, events[-1])

