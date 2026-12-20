from string.templatelib import Template, Interpolation, convert
x = 23
width = 6
for t in (t"", t"前缀", t"{x=}", t"{ x = }", t"{ x + 2 !r}",
          t"{x!s:>{width}}", t"{x}{x:.2f}", t"{ (x + 3) }", t"{ x = :.2f}"):
    print(t, t.strings, t.values, list(t))
a = Template("a", "bc", Interpolation(12,"n", "r", "03"), "d")
b = a + t"e{x}"
print(b, type(b), b.values, len(b.interpolations))
for part in b:
    match part:
        case Interpolation(value, expr, conv, spec):
            print(value, expr, conv, spec, convert(value,conv))
        case str():
            print(repr(part))
for factory in (lambda: Template(5), lambda: Interpolation(5, "x", "q"), lambda: convert(1, "z")):
    try:
        factory()
    except (TypeError, ValueError) as exc:
        print(type(exc).__name__, exc)
try:
    a.strings = ()
except AttributeError:
    print('immutable')
