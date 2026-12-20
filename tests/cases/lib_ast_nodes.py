import ast, pickle
for sample in ['x=foo(3, **kw) + a[-2:]','α=1; β=α*2','[n*n for n in data if n%3]','x: list[int] = []', 'type F[T] = tuple[T, ...]', 'from . import foo as f\nlazy import math','m = {**a, "b": [True, ..., b"123"]}']:
    tree=ast.parse(sample)
    print(ast.dump(tree))
    print(ast.unparse(tree))
    print([ast.get_source_segment(sample,n) for n in ast.walk(tree) if isinstance(n,ast.Name)])
    print(ast.compare(tree,pickle.loads(pickle.dumps(tree))))
expr=ast.parse('a and not b or c if t else 2',mode='eval')
print(ast.dump(expr))
print(ast.dump(ast.parse('print(42)',mode='single')))
print(ast.dump(ast.parse('(int, str) -> bool',mode='func_type')))
print(ast.dump(ast.parse('x = [] # type: list[int]\n# type: ignore[abc]',type_comments=True)))
print(ast.dump(ast.parse(b'# coding: latin1\nname = "\xe9"')))
print(ast.dump(ast.fix_missing_locations(ast.Expression(ast.Name('x'))),include_attributes=True))

