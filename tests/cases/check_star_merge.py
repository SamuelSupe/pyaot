x = ExceptionGroup("x", [ValueError(1), ExceptionGroup("n", [TypeError(), KeyError("a")])])
try:
    try:
        raise x
    except* ValueError as a:
        print(a.__traceback__ is x.__traceback__, a.__context__ is x.__context__, a.__cause__ is x.__cause__)
        raise
    except* TypeError as b:
        print("handled", repr(b))
except Exception as y:
    print(repr(y), y is x, y.__context__)
try:
    try:
        raise ExceptionGroup("all", [TypeError("t"), OSError("o"), ValueError("v")])
    except* ValueError:
        raise
    except* TypeError as caught:
        raise KeyError("new") from caught
except ExceptionGroup as e:
    print(repr(e))
    print(repr(e.exceptions[0].__cause__))
try:
    try:
        raise ValueError("test")
    except* ExceptionGroup:
        print("bad")
except TypeError:
    print("rejected group")
try:
    raise ValueError("foo")
except* ValueError as plain:
    print(repr(plain))
