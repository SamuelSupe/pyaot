import sys, atexit

class Callback:
    def __init__(self, value):
        self.key = value

    def __eq__(self, other):
        return isinstance(other, Callback) and self.key == other.key

    def __repr__(self):
        return f"<Callback {self.key}>"

    def __call__(self, label, *, mode="ok"):
        print("run", self.key, label, mode, sys.is_finalizing())
        if mode == "fail":
            raise ArithmeticError("unraisable")

sys.unraisablehook = lambda arg: print(arg.err_msg, arg.object is None, arg.exc_type.__name__, arg.exc_value)
start = atexit._ncallbacks()
for kind in ("remove", "keep", "remove"):
    cb = Callback(kind)
    print(atexit.register(cb, 17, mode="ok") is cb)
atexit.unregister(Callback("remove"))
print("left", atexit._ncallbacks() - start)
atexit.register(Callback("throw"), 72, mode="fail")
atexit._run_exitfuncs()
print("after", atexit._ncallbacks())
try:
    atexit.register(1)
except TypeError:
    print("rejected")
atexit.register(Callback("ignored"), 99)
atexit._clear()
atexit.register(Callback("last"), 108)
atexit.register(Callback("first"), 109, mode="fail")
