import re
rx = re.compile(r"(?P<key>\w+)=(\d+)", re.I)
s = "记录 value=17，段=93"
m = rx.search(s)
print(m[0], m.group("key", 2), m.groupdict(), m.span(), m.span(2))
print(rx.findall(s))
print([(m.start(), m.end(), m.groups()) for m in rx.finditer(s)])
print(re.split(r'([,;])', 'a,b;c'))
print(rx.sub(r'\g<key>:\2', s))
print(rx.subn(lambda m: str(int(m[2]) + 1), s, count=1))
print(re.match('a+', 'ab').group(), re.fullmatch('a|ab', 'ab').group())
print(re.search('(a)?(b+)', 'bb').groups('unused'))
try:
    re.compile('(')
except re.PatternError:
    print('invalid')
