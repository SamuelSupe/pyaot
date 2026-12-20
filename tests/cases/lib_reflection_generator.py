import inspect, sys
def gen(value):
    self = g
    print(self.gi_running, self.gi_frame is sys._getframe(), inspect.getgeneratorstate(self))
    yield value
    value *= 2
    yield value
g = gen(7)
f = g.gi_frame
print(inspect.getgeneratorstate(g), inspect.getgeneratorlocals(g))
print(next(g), g.gi_frame is f, f.f_back, inspect.getgeneratorstate(g))
try: f.clear()
except RuntimeError: print('suspended')
print(next(g), f.f_locals['value'], g.gi_frame is f)
g.close()
print(g.gi_frame, inspect.getgeneratorstate(g))
async def child(x): return x
co = child('async')
print(co.cr_frame is co.cr_frame, inspect.getcoroutinelocals(co))
co.close()

