import re
for pat in ('a*','.*?','x*','(?=a)|a','(.*)','|b','^|$','(?<=.)','(?=b)|b+','(x)?'):
    for subject in ('ab','βb','a\n'):
        print(pat,re.findall(pat,subject),re.split(pat,subject),re.subn(pat,'#',subject))
        print([m.span() for m in re.finditer(pat,subject)])
p = re.compile(r'(?i)(?m)hi$')
print(int(p.flags),p.search('1 HI\nnext').span(),re.match('x$','x\n').span())
print(re.findall(r'(?a:\w+)=([\w]+)', 'a=雪 b=☂ é=être'))
print(re.findall(r'[\[\]*?]', 'a[b]c*?'))
for bad in ['abc(', '[[', 'abc)', '\\q']:
    try: re.compile(bad)
    except re.PatternError as e: print(e.pos,e.lineno,e.colno)
