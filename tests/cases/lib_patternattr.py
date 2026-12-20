import ast
class Row:
    __match_args__ = ('a',)
    a, _, b = 1, 2, 3
match Row():
    case Row(_, _=2, b=n): print(n)
    case _: print('bad')
p=ast.parse("match x:\n case Row(a, _=z): pass").body[0].cases[0].pattern
print(p.kwd_attrs,ast.unparse(p))

