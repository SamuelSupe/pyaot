calls = []
def emit(x):
    calls.append(x)
    return x
def test(a, b):
    return emit(a) + emit(b)
for a, b in [(2, 3), (2**62 - 1, 1), (2**80, 2), (1.25, 2), ('a', 'b'), ([], 0)]:
    try:
        print(test(a, b))
    except TypeError:
        print('caught')
    print(calls)
    calls.clear()
