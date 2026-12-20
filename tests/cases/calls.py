def deco(fn):
    def inner(*args, **kwargs):
        print(fn.__name__)
        return fn(*args, **kwargs)
    return inner

@deco
def args(x, /, y=3, *rest, z, a=4, **extra):
    return x, y, rest, z, a, extra

print(args(1, z=2, x=7))
print(args(*[1, 2, 3], **{'z': 8, 'a': 7}))
try:
    args(1, z=2, **{'z': 3})
except TypeError:
    print('duplicate')
print([(i, j) for i in range(5) if i % 2 for j in range(i)])
print({x: x**2 for x in range(3)}, sorted({i % 4 for i in range(8)}))
