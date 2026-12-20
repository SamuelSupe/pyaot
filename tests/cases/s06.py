import gc
gc.collect()
a = []
a.append(a)
b = a
del a
gc.collect()
b.append('alive')
print(b[0] is b, b)
del b
print(gc.collect() > 0)
