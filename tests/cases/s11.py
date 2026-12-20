class A:
    def __add__(self, other):
        return 'A'
class B(A):
    def __radd__(self, other):
        return 'B'
def calc(x, y):
    return x + y
x, y = A(), B()
for _ in range(100):
    assert calc(x, y) == 'B'
print(calc(x, y))
B.__radd__ = lambda self, other: 'new'
print(calc(x, y))
del B.__radd__
print(calc(x, y))
