calls = []
def operand(label):
    calls.append(label)
    return object()

operand('target').attr: operand('annotation')
operand('container')[operand('key')]: operand('annotation')
def run():
    (missing): int
    try:
        return missing
    except NameError as error:
        return type(error).__name__, error.name
print(calls, run())

class C:
    first = [(lambda: __classdict__)() for _ in range(1)]
    fn = lambda: __classdict__
    after = 123

print(C.first[0]['after'], C.fn()['after'], C.fn() is C.first[0])
C.after = 456
print(C.fn()['after'], C.first[0]['after'])
