import unicodedata as uni, io
s = '\ud800|' '\udfff' + '\U0000DC80' + '\U000f0000\U000f0801\U000f087f' + '😀\ufffd'
print(len(s),ascii(s),[hex(ord(c)) for c in s])
print(ascii(s[::-1]), ascii(s[::2]), ascii(''.join(reversed(s))))
print(s.index('\U000f0801'), s.count(''), s.count('\ud800'), s.count(chr(0xf0000)))
print([uni.category(c) for c in s], all(c==chr(ord(c)) for c in s))
print(ascii(s.translate(str.maketrans('\ud800\udfff\U000f0000','abc'))))
print(ascii(s.replace('','-',5)), ascii(s.center(13,'+')))
print(ascii(sorted(s)),ascii(uni.normalize("NFC", s)))
print(ascii(f"\ud800{len(s)}\uDfff"),ascii(rf"\ud800{len(s)}\uDfff"),ascii(r'\ud800'), ascii('\\ud800'))
x=io.StringIO(s)
print(x.read(6)==s[:6],x.tell(),x.read()==s[6:])
x.seek(1)
print(x.write(s),x.getvalue()==s[:1]+s)

