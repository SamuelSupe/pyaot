import sys, io, builtins
from contextlib import redirect_stdout

class Repr:
    def __repr__(self):
        return f"item({builtins._!r})"
s = io.StringIO()
with redirect_stdout(s):
    sys.displayhook(55)
    before = builtins._
    result = Repr()
    sys.displayhook(result)
    sys.displayhook(None)
print(repr(s.getvalue()), before, builtins._ is result, sys.displayhook is sys.__displayhook__)
raw = io.BytesIO()
text = io.TextIOWrapper(raw, encoding="ascii")
with redirect_stdout(text):
    sys.displayhook(("𝄞", "水", 42))
text.flush()
print(raw.getvalue(), builtins._)
