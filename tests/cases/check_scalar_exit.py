def accumulate(n, x):
    result = 0
    for i in range(n):
        result += x + i
    return result

def nested(n, x):
    s = 0
    for i in range(n):
        for j in range(i, n):
            s += x * j + i
            if s < 0:
                break
    return s

def unstable(n, x):
    i = 0
    while i < n:
        i += 1
        if i == 5:
            x = x * 2
        x += i
    return x

def maybe(x):
    if x:
        n = x
    return n + 1

def boundaries(x, n):
    return (x // n) + (x % n) - (-n)

def bits(x, n):
    return (~(x & n) | (x ^ n)) + n

def shift(x):
    return -x + 1

def later(n):
    total = 0
    for i in range(n * 3):
        total += i
    return total

def booleans(x):
    if not x:
        return False
    x = x > 2
    return x + True

limit = 2**62 - 1
for n, x in [(0, 0), (6, 71), (7, limit // 3), (5, -limit), (12, -(2**61)), (3, 2 ** 80), (4, 1.25)]:
    print(accumulate(n, x), nested(n, x), unstable(n, x), shift(x), booleans(x))
for x in [0, 1, True, 2**62 - 1, -(2**62)]:
    try:
        print(maybe(x))
    except UnboundLocalError:
        print("unbound")
    for n in [-1, 0, 1, 2, -7, 71]:
        try:
            print(bits(x,n), boundaries(x,n))
        except ZeroDivisionError as e:
            print(type(e).__name__)

import builtins
original = range
log = []
def substitute(n):
    log.append(n)
    return [2, 5, 7]
range = substitute
print(accumulate(3, limit), log)
del range
builtins.range = substitute
print(accumulate(3, 10), log)
builtins.range = original
print(accumulate(7, 8), later(5))
