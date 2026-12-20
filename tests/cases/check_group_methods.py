x = ExceptionGroup("x", [ValueError(1), ExceptionGroup("n", [TypeError(), KeyError("a")])])
print(x.args, repr(x), str(x), x.exceptions)
print(x.split(Exception)[0] is x, x.split(ValueError), x.subgroup(lambda e: isinstance(e, KeyError)))
x.add_note("note")
a, b = x.split(ValueError)
print(a.args, b.args, a.__notes__ is x.__notes__, a.__notes__)
print(repr(x.subgroup((ValueError, KeyError))), x.subgroup(RuntimeError))
print(repr(x.derive([IndexError()])))
g = BaseExceptionGroup("mixed", [KeyboardInterrupt(), ValueError("foo")])
print(type(g).__name__, [type(v).__name__ for v in g.split(Exception)])
class Special(ExceptionGroup):
    def derive(self, seq):
        return type(self)(self.message, seq)
print([type(v).__name__ for v in Special("a", [KeyError(), TypeError()]).split(TypeError)])
