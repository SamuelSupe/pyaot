from pathlib import Path
s = 'æ汉🙂'
for name in ("utf-8","utf_8_sig","utf-16","utf-16-be","utf-16-le","utf-32","utf-32-be"):
    b = s.encode(name)
    print(name,b.hex(),b.decode(name)==s)
for name in ("ascii","latin-1"):
    for policy in ("ignore","replace","backslashreplace","xmlcharrefreplace"):
        print(name, policy, s.encode(name, policy))
    try:
        s.encode(name)
    except UnicodeEncodeError as e:
        print(e.encoding, e.object, e.start,e.end, e.reason)
b = b'a\xff\xea\x80'
for policy in ("replace","ignore","backslashreplace"):
    print(b.decode("utf-8", errors=policy))
try:
    b.decode()
except UnicodeDecodeError as e:
    print(e.encoding,e.object,e.start,e.end,e.reason)
p = Path("latin.txt")
p.write_text(s, encoding="latin-1", errors="replace")
print(p.read_bytes(),p.read_text("latin1"))
