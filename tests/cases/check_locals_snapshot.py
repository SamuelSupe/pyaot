def build(first, second):
    last = first + second
    snap = locals()
    snap["last"] = 9
    print(last, sorted(snap), snap is locals())
    last *= 2
    print(snap['last'], vars()['last'])
build(1, 2)
print(locals() is globals())
class C:
    locals()['a'] = 8
print(C.a)
