import re, warnings
p = re.compile(r'(?P<letter>[A-Z])(?P<number>[0-9]+)?')
print(p.subn(r"\g<number>-\1-\g<0>", 'A B21'))
print(p.match('A').expand(r'\g<letter>(\g<number>)'))
for bad in ('[', '(?P<foo>A)(?P<foo>B)', '(?<=a+)b', r'(?P<1>.)', r'\18'):
    try:
        re.compile(bad)
    except re.PatternError as e:
        print(type(e).__name__, e.msg, e.pos, e.lineno, e.colno)
with warnings.catch_warnings(record=True) as warned:
    warnings.simplefilter('always')
    re.compile('[[a-z]')
    print([(w.category.__name__, str(w.message)) for w in warned])
def sub(m):
    return None if m.group(2) is None else '[' + m.group(1) + ']'
print(p.sub(sub, 'A BC2'))

