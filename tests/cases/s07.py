def capture():
    late, early = [], []
    for i in range(3):
        late.append(lambda: i)
        early.append(lambda i=i: i)
    return late, early

for fs in capture():
    print([f() for f in fs])

def counter():
    n = 0
    def tick(i=1):
        nonlocal n
        n += i
        return n
    return tick

c = counter()
print(c(), c(2), c())
