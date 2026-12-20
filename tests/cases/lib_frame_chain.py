import sys
def leaf():
    return sys._getframe()
def middle(t):
    value = leaf()
    name = value.f_back.f_code.co_name
    t += 1
    return value, name
def top():
    return middle(10)
frame, name = top()
print(name, frame.f_back.f_locals['t'], frame.f_back.f_back.f_code.co_name)
print(frame.f_back.f_back.f_back is sys._getframe())
def gen():
    yield sys._getframe().f_back.f_code.co_name
def step(g):
    return next(g)
g = gen()
print(step(g), g.gi_frame.f_back)
g.close()
def nested(n):
    if n == 0:
        return sys._getframe(2)
    return nested(n - 1)
cur = nested(15)
print(cur.f_locals['n'], cur.f_back.f_locals['n'])
