"""Oracle only. Neither compilation nor application startup imports this file."""
import codecs
import sys

name = sys.argv[1]
encode = codecs.getencoder(name)
decode = codecs.getdecoder(name)

for cp in range(0x110000):
    if 0xd800 <= cp <= 0xdfff:
        continue
    data = encode(chr(cp), 'ignore')[0]
    if data:
        print('E', f'{cp:x}', data.hex())


def shifts():
    for value in range(256):
        yield bytes([value])
    if name == 'hz':
        yield b'~~'
        prefixes = [b'~{']
    elif name == 'iso2022_kr':
        prefixes = [b'\x1b$)C\x0e']
    else:
        for prefix in [b'\x1b(J', b'\x1b(I', b'\x1b.A\x1bN', b'\x1b.F\x1bN']:
            for value in range(32, 128):
                yield prefix + bytes([value])
        prefixes = [b'\x1b$B', b'\x1b$@', b'\x1b$A', b'\x1b$(C', b'\x1b$(D',
                    b'\x1b$(O', b'\x1b$(P', b'\x1b$(Q']
    for prefix in prefixes:
        for first in range(33, 127):
            for second in range(33, 127):
                yield prefix + bytes([first, second])


if name.startswith('iso2022_') or name == 'hz':
    for raw in shifts():
        try:
            text = decode(raw)[0]
        except UnicodeDecodeError:
            continue
        if text:
            print('D', raw.hex(), ' '.join(f'{ord(c):x}' for c in text))
    sys.exit(0)


def check(raw):
    try:
        text = decode(raw)[0]
    except UnicodeDecodeError:
        return False
    if len(text) == 2:
        assert text.encode(name) == raw
    print('D', raw.hex(), ' '.join(f'{ord(c):x}' for c in text))
    return True


for hi in range(256):
    if check(bytes([hi])):
        continue
    for lo in range(256):
        if hi == 0x8f and name.startswith("euc_j"):
            for third in range(256):
                check(bytes([hi, lo, third]))
        elif name == 'gb18030' and 0x81 <= hi <= 0xfe and 48 <= lo <= 57:
            for third in range(0x81, 0xff):
                for last in range(48, 58):
                    check(bytes([hi, lo, third, last]))
        else:
            check(bytes([hi, lo]))

