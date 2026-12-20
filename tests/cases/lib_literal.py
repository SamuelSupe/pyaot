import ast
for text in [
    "   {'items': [42, -1.25e2, True, None], 'empty': set(), 7: (2, ...)}",
    r"""["A\n\t\U0001f600",b'\377\x41', r'\n', u'你好' "ab", "\N{SNOWMAN}"]""",
    "-4+2.5j, +5, 1_000, 0o75, 0xa_b, 0b11, 2.0e+2",
    "((False, ), [], (), {}, (2), -1j)", "[1, # a\n 2, 3,]"]:
    print(ast.literal_eval(text))
print(sorted(ast.literal_eval("{20, 3, 4}")))
for value in ["a.b.c", "len('xyz')", "set([0])", "1 + 2", "True or False", "2 ** 3", "__import__('sys')", "[x for x in range(3)]"]:
    try:
        ast.literal_eval(value)
    except (ValueError, SyntaxError):
        print("rejected",value)

