import ast, copy, warnings
node = ast.parse("def f(x, *args, **kw):\r\n    return x\r").body[0]
print(repr(node))
print(ast.get_source_segment("def f(x, *args, **kw):\r\n    return x\r", node.args.kwarg))
print(ast.Name.__annotations__, ast.withitem.__doc__)
a = ast.Name("old")
a.side = 3
b = copy.replace(a, id="new")
print(repr(a), repr(b), hasattr(b, 'side'))
print(ast.dump(ast.parse("match x:\n case -2+1j: pass", optimize=1)))
with warnings.catch_warnings(record=True) as w:
    warnings.simplefilter('always')
    ast.parse("x = 2and 4\ns = '\\z'\ns = '\\777'\n", filename="invalid.py")
    print([(i.lineno, i.category.__name__, i.filename) for i in w])
