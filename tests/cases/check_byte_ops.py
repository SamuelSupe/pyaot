data = bytearray(b"hello")
alias = data
data[1:4] = b"XYZ!"
data[::-2] = [66, 67, 68]
print(data, alias, data == bytes(data), b"BC" in data, bytearray(b"Z") in b"AZ")
del data[4:0:-2]
data += b"xy"
data *= 2
data.insert(-1, 99)
print(alias is data, data.pop(-2), data.copy(), data.reverse(), data)
data.resize(3)
data.resize(6)
print(data, data.hex(":", -2), data.rpartition(b"\0"))
print(bytearray.fromhex("ab 09 21").hex(b"-", 2))
print(bytes.fromhex(b"00 77 ff").hex(" ", 0))
print(b"hello bunny".translate(bytes.maketrans(b"el", b"EL"), delete=b"uy"))
print(b"%02x" % 15, b"abc".startswith((b"xy", b"a", 1)), b"\x80\x85".isspace())
for cls in [bytes, bytearray]:
    subject = cls(b" \x85\xff XYZ7\nNew\t\x1cTwo\r\n ")
    print(subject.split(), subject.strip(), subject.rsplit(None, 1), subject.splitlines())
    print(subject.lower(), subject.title(), subject.swapcase(), subject.upper())
    print(subject.partition(b"XYZ"), subject.rfind(119), subject.count(32))
    print(cls(b"7").zfill(4), cls(b"ae").center(7, b"*"), cls(b"-").join([b"a", b"B"]))
    print(cls(b"123").isdigit(), cls(b" \t\n\v\f").isspace())
try:
    data[::2] = b"A"
except ValueError:
    print("wrong length")
class Blob:
    def __bytes__(self): return b"hi"
print(bytes(Blob()))
for n in (None,0,-1,2,6,-7,10**100):
    b = bytearray(b"hello")
    try:
        print(n, b.take_bytes(n), b)
    except IndexError:
        print("outside",b)
b = bytearray(b"held")
with memoryview(b) as active:
    try:
        b.take_bytes(0)
    except BufferError:
        print("exported", active.tobytes())
print(b.take_bytes(),b)
