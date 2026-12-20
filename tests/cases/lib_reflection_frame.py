import inspect, sys

def call(inner):
    return inner(11, 14, True, label='go')


def worker(x, y=10, *args, **kw):
    frame = inspect.currentframe()
    check = 'present'
    print(inspect.isframe(frame), frame is sys._getframe(), frame.f_locals['check'])
    print(sys._getframemodulename(), sys._getframemodulename(1), sys._getframemodulename(999))
    a = inspect.getargvalues(frame)
    print(a.args, a.varargs, a.keywords, inspect.formatargvalues(*a))
    chain = inspect.stack(0)
    print([rec.function for rec in chain[:3]], chain[0].frame is frame, chain[1].frame is frame.f_back)
    print(chain[0].lineno, chain[0].positions.lineno, chain[0].positions.end_lineno)
    print(inspect.getouterframes(frame,0)[1].function)
    try: frame.clear()
    except RuntimeError: print('executing')
    return frame


f = call(worker)
print(f.f_code is worker.__code__, f.f_locals['x'])
f.clear()
print(len(f.f_locals))

