import gc
def gen():
    x = []
    x.append(x)
    try:
        yield x[0] is x
    finally:
        print('closed')
gc.collect()
g = gen()
print(next(g))
g.close()
g.close()
del g
print(gc.collect() > 0)
