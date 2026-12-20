class Token(str): pass
class Wrapped:
    def __str__(self): return Token("hello")
    def __repr__(self): return Token("token")
class Word(str):
    def __str__(self): return "word"
for op in (str,repr,ascii):
    print(op(Wrapped()),type(op(Wrapped())).__name__)
token=''.join(['ab','cd'])
print(''.join([token]) is token, type(''.join([Token(token)])).__name__)
print(str(object=b'abc',encoding='ascii'),str(errors='ignore'),'%s'%Word("xx"),"{}".format(Word("xx")))
for sub in (' ', '-s','#','z'):
    try: print(format('abc',sub))
    except ValueError as e: print(type(e).__name__)

