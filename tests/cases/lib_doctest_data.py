import doctest
example = "Intro\n\n    >>> x = 3\n    >>> x + 1\n    4\n"
p=doctest.DocTestParser()
print([(e.source,e.want,e.indent) for e in p.get_examples(example)])
print(doctest.OutputChecker().check_output('a...b','axyzb',doctest.ELLIPSIS))
print(doctest.script_from_examples(example))

