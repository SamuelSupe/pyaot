import sys, tracemalloc

def allocate(size):
    return b'a' * size

tracemalloc.start(4)
tracemalloc.clear_traces()
obj = allocate(4 * 1024**2)
size = sys.getsizeof(obj)
trace = tracemalloc.get_object_traceback(obj)
print(tracemalloc.is_tracing(), tracemalloc.get_traceback_limit(), trace[-1].lineno)
snapshot = tracemalloc.take_snapshot()
print(any(row.size == size and row.traceback == trace for row in snapshot.traces))
before, peak = tracemalloc.get_traced_memory()
del obj
after, high = tracemalloc.get_traced_memory()
print(before >= size, before - after > size - 65536, high >= peak)
tracemalloc.reset_peak()
print(tracemalloc.get_traced_memory()[1] < peak)
tracemalloc.clear_traces()
print(tracemalloc.get_traced_memory())
tracemalloc.stop()
print(tracemalloc.is_tracing(), tracemalloc.get_traced_memory())
