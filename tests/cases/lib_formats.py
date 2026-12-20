for spec in (".3", ".3g", "#.3", "z.2f", "10", ".0", "+.2f", "_.6_f", "z", "#.0e", "05", " .1"):
    out = []
    for x in (-0., -0.0003, 3., 1.2e4, 999.9, 0.000099999, None, 4+2j, 2j):
        try:
            out.append(format(x, spec))
        except Exception as e:
            out.append(type(e).__name__)
    print(spec, out)
for spec, x in [("+#012_x", 0xABCDE), ("#020_b", -54321), ("010,d", 1234), ("0=+14,.2f", -34.5), ("\u2605^8c", 65), ("09s", "xy")]:
    print(repr(format(x, spec)))
print("{0[x][1]:*^{w}}".format({"x":[0,"雪"]}, w=8))
for spec, x in [("%#08.4x", 5), ("%*.*f", (12, 3, 1.55)), ("%-05s", "a"), ("%*s", (-4, "x")), ("%c", "雪"), ("%05.2d", 9), ("%*.*s", (5, -1, "abc")), ("%d", 2.99), ("%0#5o", -5)]:
    print(repr(spec % x))
print("%(a(b))s:%(code)03d" % {"a(b)": "ev", "code": 5})
print(b"[%-8b] %c %#05x %r" % (bytearray(b"AB"), 255, 15, "雪"))
print(bytearray(b"%(key)s = %(value)04d") % {b"key": b"count", b"value": 5})
