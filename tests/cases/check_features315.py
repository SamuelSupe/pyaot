MISSING = sentinel("MISSING", repr="<empty>")
print(type(MISSING).__name__, repr(MISSING), MISSING.__name__, MISSING.__module__, bool(MISSING))
print(sentinel("END") is sentinel("END"))
d = frozendict(a=1)
print(d, frozendict(), d.copy() is d, d | {"b": 2}, {"q": 4} | d)
print(frozendict.fromkeys("abc", 9))
print({d: 7}[frozendict({"a": 1})])
try:
    d["a"] = 5
except TypeError:
    print("frozen")
chunks = [[1, 2], [], [3], [1]]
print([*chunk for chunk in chunks])
print(sorted({*chunk for chunk in chunks}))
print(list((*entry for entry in chunks if entry)))
print({**piece for piece in [{"a": 1}, {"a": 3, "b": 2}]})
