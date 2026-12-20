import re, pickle, copy
from array import array

for pattern, text in [
    (r"(?P<word>\w+)(?P<sep>[-:])(?P=word)(?(sep)!|$)", "a:x 松-松! b:b!"),
    (r"(?<=(ab))(?=(c))\2", "abc abcd"),
    (r"((a)|(bc))*?d", "abcbcd ad d"),
    (r"a*+a|(?>a|ab)c", "aaa abc ac"),
    (r"\B|\b|\w+|.", "你🙂\udc80"),
    (r"(?i:[a-z\u0e00-\u0fff]+)", "Kxİſ ก"),
    (r"(a)?(?(1)b|x)", "xxab"),
    (r"((?:x?)*)*", "xx y")
]:
    p = re.compile(pattern)
    print(repr(p), [(m.regs, m.lastindex, m.lastgroup) for m in p.finditer(text)])
    duplicate = pickle.loads(pickle.dumps(p))
    print(duplicate == p, hash(p) == hash(duplicate), copy.deepcopy(p) is p)
s = re.Scanner([(r"\d+", lambda s,t:int(t)), (r"\s+", None),
                (r"\w+", lambda s,t:t.upper())])
print(s.scan('first 21 two 07!last'))

x = bytearray(b'abcd')
m = re.search(b'b.+', x)
it = re.finditer(b'.', x)
try:
    x.extend(b'x')
except BufferError:
    print('pinned')
print([entry.span() for entry in it])
del it
x[:] = b'xy'
print(m.group(), m.span(), repr(m))
print(re.findall(rb'[\x80-\xff]+', array('B', [0, 128, 255, 2])))
print(re.match(r'(x)*y', 'x' * 50000 + 'y').span(1))
