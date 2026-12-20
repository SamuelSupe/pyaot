def tables():
    return [(10, 1), (20, 2), (30, 3)], {0: 'first', True: 'b', 1.0: 'c', 0: 'd'}, {1,2,3,4}
a,b,c = tables()
a.reverse()
del b[0]
c.clear()
x,y,z = tables()
print(x, y, sorted(z), x is a, y is b, z is c)
def values():
    return (None, True, False, ..., 0, -123, 2.5, -0.0, 2j, -3j, 0xfffffffffffffffff, -0xFFFFFFFFFFFFF, ('λ',b'test'))
print(values(), values() is values())
def side(n):
    print(n)
    return n
print([side(1), 2, side(3)], {side(1): side(2), 3:4, 5:6})
a = ([],); b = ([],); a[0].append(5)
print(a, b, a is b)

