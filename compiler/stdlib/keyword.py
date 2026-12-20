"""Python 3.15 hard and contextual keywords."""
kwlist = ("False None True and as assert async await break class continue def del elif else "
          "except finally for from global if import in is lambda nonlocal not or pass raise "
          "return try while with yield").split()
softkwlist = ["_", "case", "lazy", "match", "type"]
_keywords = frozenset(kwlist)
_soft = frozenset(softkwlist)


def iskeyword(name):
    return name in _keywords


def issoftkeyword(name):
    return name in _soft
