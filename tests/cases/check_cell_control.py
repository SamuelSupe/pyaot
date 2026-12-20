def outer(start):
    def f():
        value = 2
        return (start, sorted(locals().items()))
    funcs = [lambda: k for k in range(3)]
    vals = [(current := j * 2) for j in range(4)]
    deferred = ((other := n + current) for n in range(3))
    print(vals, current, list(deferred), other, f())
    return funcs
print([g() for g in outer(7)])
flag = 3
def start():
    flag = 9
    def middle():
        global flag
        return lambda: flag
    return middle()
print(start()())
def empty():
    def setter():
        nonlocal temp
        temp = 9
    try:
        print(temp)
    except UnboundLocalError:
        print('missing')
    setter()
    temp += 2
    return temp
print(empty())
