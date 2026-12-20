from pprint import pformat
from collections import OrderedDict, Counter, namedtuple
from textwrap import wrap, dedent, shorten, indent
print(pformat({"x": [1, 2, 3, 4], "a": (False, None, "雪")}, width=20))
print(pformat(OrderedDict(z=[1, 2], b=Counter("abcdab")), width=18))
print(wrap("cat-dog   two three four five", width=9, subsequent_indent=".."))
print(shorten("  Hello there   my friend", width=15, placeholder="..."))
print(indent(dedent("    first\n      second\n\n    last"), "> "))
