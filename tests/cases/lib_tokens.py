import token,tokenize,io
for sample in ['def f(x=2):\n    # hello\n    return "世界"+str(x)\n', 'if x:\n\tx +=3', "a='''a\nb'''\n", 'f"hi {{item}} {v!r:06d}"', 't"hello {name}"\n', 'a=(\n  1,\n  2)\r\n','\n\n#end','x= (2 +\n', 'é=2 ** 3\n', 'x = "a', 'if True:\r\n    a=8\r\nx=1\r\n']:
    items=[]
    try:
        for t in tokenize.generate_tokens(io.StringIO(sample).readline):
            print(token.tok_name[t.type],repr(t.string),t.start,t.end,repr(t.line),t.exact_type)
            items.append(t)
    except Exception as e: print(type(e).__name__,str(e))
    else: print(repr(tokenize.untokenize(items)))
for data in [b'print(1)\n', b'# coding: latin-1\nprint("\xe4")\n',b'\xef\xbb\xbf#hi\n']:
    parts=list(tokenize.tokenize(io.BytesIO(data).readline))
    print(parts[0],tokenize.untokenize(parts))

