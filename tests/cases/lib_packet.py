import struct
header = struct.Struct("!4sBBHI")
packet = bytearray(header.size + 5)
header.pack_into(packet, 0, b"MSG", 3, 1, 109, 5)
packet[-5:] = b"hello"
print(header.size, header.format, packet.hex())
print(header.unpack_from(memoryview(packet)), struct.unpack_from(">I", packet, offset=-9))
print(list(struct.iter_unpack("!H", packet[4:12])))
print([struct.calcsize(f) for f in ("@ci", "@i0q", "@bHL", ">bHL", "=lL", "@nNP", "2h3x?")])
for fmt, values in [("<bBhHiI", (-1, 255, -3, 65535, -7, 2**32-1)), ("!e3xfd", (0.125, 1.5, -1e30)), (">FD", (1-2j, 2+3.5j)), ("2c4p?0s", (b"A", b"B", b"hello", True, b"test"))]:
    data = struct.pack(fmt, *values)
    print(fmt, data.hex(), struct.unpack(fmt, data))
for fn, args in ((struct.pack, ("<I", -1)), (struct.unpack, ("I", b"\0")), (struct.calcsize, ("=P",)), (struct.iter_unpack, ("", b"")), (struct.pack_into, ("i", b"1234", 0, 1))):
    try: fn(*args)
    except (TypeError, struct.error) as e: print(type(e).__name__)

