events = []
class X:
    def __init__(self, n):
        self.n = n
    def __add__(self, x):
        events.append(('add',self.n,x))
        return self.n + x

def add(x, y):
    return x + y
def simply(x):
    i = 0
    while i < x:
        i += 1
    return i
def escaped(x):
    result = range(x)
    return result, x+1
def mixed(x):
    a = 2
    if x:
        a = None
    return a + 1
def bad_range(n):
    a = 0
    n = None
    for i in range(n):
        a += i
    return a

for x, y in [(3, 5), ("a","b"),(2**62-1,2),(X(4),8),([3],[5])]:
    print(add(x, y))
print(events)
print(simply(17), escaped(2))
for f in (bad_range, mixed):
    try:
        f(1)
    except TypeError:
        print("caught")
