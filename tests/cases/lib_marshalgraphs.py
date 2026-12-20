import marshal
t = ([], {})
t[0].append(t)
t[1]["root"] = t
for version in range(7):
    try:
        a, b = marshal.loads(marshal.dumps([t, t], version))
        print(version, a is b, b[0][0] is a, a[1]["root"] is b)
    except ValueError as e: print(version, type(e).__name__)
bad = slice([], 3)
bad.start.append(bad)
try:
    marshal.dumps(bad)
except ValueError as e: print(type(e).__name__)
shared = frozendict(ok=1)
left, right = marshal.loads(marshal.dumps([shared, shared]))
print(left is right)
for f in (lambda: marshal.dumps((lambda: 1).__code__, allow_code=False), lambda: marshal.loads(b"c", allow_code=False)):
    try: f()
    except Exception as e: print(type(e).__name__)

