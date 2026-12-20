import gc

gc.collect()
gc.disable()
try:
    initial = gc.get_count()[0]
    for i in range(20000):
        pair = [{}, []]
    after = gc.get_count()[0]
    print(abs(after - initial) < 32)
    keep = [[] for _ in range(300)]
    retained = gc.get_count()[0] - after
    print(retained >= 299)
    del keep
    # A small free list persists on the reference implementation.
    print(abs(gc.get_count()[0] - after) < retained // 2)
finally:
    gc.enable()
