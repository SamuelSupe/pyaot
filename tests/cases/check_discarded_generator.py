import gc
events = []
def run(n):
    try:
        yield n
    finally:
        events.append(n)
def drive():
    g = run(1)
    print(next(g))
    del g
    print(events)
    g = run(2)
    del g
    print(events)
    g = run(3)
    print(next(g))
    g.close()
    g.close()
    del g
    print(events)
drive()
gc.collect()
print(events)
