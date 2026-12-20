import io, sys
class Text(str): pass
class Binary(bytes): pass
class Mutable(bytearray): pass
for v in ('', Text()):
    print(v.maketrans('ab','bc','x'))
    print('abxcd'.translate(v.maketrans('ab','bc','x')))
for v in (b'',bytearray(),Binary(),Mutable()):
    print(type(v.fromhex('41 62')).__name__, v.fromhex('41 62'))
    print(b'ab'.translate(v.maketrans(b'ab', b'xy')))
print(sys.stdout.buffer is sys.stdout.buffer)
class Reader:
    open = io.open
with Reader().open('file.txt', 'w+', encoding='utf-8', newline=None) as f:
    print(f.buffer is f.buffer, f.buffer.raw.name, f.write('a\nb'))
    f.seek(0)
    print(list(f))

