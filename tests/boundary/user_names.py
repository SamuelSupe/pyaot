def eval(arg):
    return arg + 10

def test(exec, compile):
    return exec(compile(3))

class Unsupported(Exception):
    pass

print(eval(1), test(lambda x: x + 2, lambda x: x * 5))
try:
    raise Unsupported("application error")
except Unsupported as e:
    print(str(e))
