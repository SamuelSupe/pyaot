from ast import literal_eval, parse, dump
for expr in ['1j','2+3j','-0x123','0x123456789abcdef01234567890',"(1, 'foo', ...)", "{'x':+2}", 'set()', "r'\\u0041'", "'\\ud800'", '[1, 2, 3]']:
    print(repr(literal_eval(expr)))
for expr in ['1 + 2', 'x = 3', 'len([])', 'a.b', '[x for x in range(3)]']:
    try: print(literal_eval(expr))
    except Exception as e:print(type(e).__name__)
for expr in ['1+','def f(:\n    pass','1=1','a()=0']:
    try:print(dump(parse(expr)))
    except SyntaxError as e:print(type(e).__name__,e.filename,e.lineno)

