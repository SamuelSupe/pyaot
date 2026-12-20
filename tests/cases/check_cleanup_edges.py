import gc
events = []
class Token:
    def __init__(self, n):
        self.n = n
    def __del__(self):
        events.append('drop ' + self.n)
def failing():
    try:
        1 + Token('arg')
    except TypeError:
        events.append('handler')
    try:
        items = [Token('list'), 1 // 0]
    except ZeroDivisionError:
        events.append('nested')
    finally:
        events.append('finally')
    print(events)
def stream(n):
    try:
        yield 1
        yield 2
    finally:
        events.append('close ' + n)
def loops():
    for q in stream('break'):
        events.append(q)
        break
    events.append('after')
    for q in stream('nested'):
        try:
            break
        finally:
            events.append('cleanup')
    print(events)
    for item in [Token('iter')]:
        pass
    del item
    print(events)
    for item in stream('counter'):
        if item == 1:
            continue
        break
    print(events)
gc.disable()
failing()
loops()
gc.enable()
