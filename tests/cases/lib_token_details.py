import io, tokenize, token
samples = ['if True:\n    x=2\n  y=3\n', 'if a:\n\tx=1\n        y=2\n', 'f"{y!s:>{w}}"\n', 't"Ω{x}"\n', 'a = 3 + \\\n  2\n', 'π = "\\N{SNOWMAN}"\r\n']
for src in samples:
    try:
        data = list(tokenize.generate_tokens(io.StringIO(src).readline))
        print([(token.tok_name[t.exact_type], t.string, t.start, t.end) for t in data])
        print(repr(tokenize.untokenize(data)))
    except SyntaxError as e:
        print(type(e).__name__, e.msg, e.lineno, e.offset, repr(e.text))

import ast
for source in ['if a:\n\tx=1\n        y=2\n', 'if x:\n    y = [1,\n\t\t2]\n', 'if x:\n\tz=1\n\tz=2\n']:
    try:
        print(type(ast.parse(source)).__name__)
    except SyntaxError as e:
        print(type(e).__name__, e.lineno, e.offset, e.end_offset, repr(e.text))
for source in ['f"{x:}"', 'f"{x:{w}}"', 't"{x:{w}.{s}}"', 'f"{x:{w}d}"', 'f"{x}{y}"', 't"{x:}"', 'f"{x:{y:{w}}}"', 'f"{ {1: 2} }"']:
    print([(token.tok_name[t.type], t.string, t.start) for t in tokenize.generate_tokens(io.StringIO(source).readline)
           if 'MIDDLE' in token.tok_name[t.type]])

