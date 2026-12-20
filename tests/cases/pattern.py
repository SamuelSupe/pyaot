class Point:
    __match_args__ = ('x', 'y')
    def __init__(self, x, y):
        self.x, self.y = x, y

def guard(x):
    print('guard', x)
    return x > 0

for value in [Point(1,2), Point(-1,0), {'name':'a', 'n':42}, [1,2,3,4], 'hi', 3]:
    match value:
        case Point(x, y) if guard(x):
            print(x, y)
        case {'name': name, **other}:
            print(name, other)
        case [a, *rest, z]:
            print(a, rest, z)
        case 1 | 2 | 3 as i:
            print('small', i)
        case _:
            print('other')
