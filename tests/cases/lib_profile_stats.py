import cProfile
import io
import os
import pstats
import sys
from profiling.tracing import Profile

ticks = 0

def timer():
    return ticks

def leaf():
    global ticks
    ticks += 5
    return 2

def rec(depth):
    global ticks
    ticks += 2
    if depth:
        return leaf() + rec(depth - 1)
    return 0

print(cProfile.Profile is Profile)
prof = Profile(timer, 0.001, builtins=False)
print(prof.runcall(rec, 3))
stats = pstats.Stats(prof, stream=io.StringIO())
for fun, info in sorted(stats.stats.items()):
    if fun[2] in ("rec", "leaf"):
        cc, nc, tt, ct, callers = info
        print(fun[2], cc, nc, round(tt, 6), round(ct, 6),
              sorted((key[2], vals[0], vals[1]) for key, vals in callers.items() if key[2] == "rec"))
stats.sort_stats(pstats.SortKey.CUMULATIVE).print_stats()
print("leaf" in stats.stream.getvalue(), "rec" in stats.get_stats_profile().func_profiles)
prof.dump_stats("stats.pck")
try:
    print(pstats.Stats("stats.pck").stats == stats.stats)
finally:
    os.remove("stats.pck")
prof.clear()
print(prof.getstats(), sys.monitoring.get_tool(sys.monitoring.PROFILER_ID))

def raises():
    max([1, 2], key=int)
    raise LookupError

try:
    with Profile() as prof:
        raises()
except LookupError:
    prof.create_stats()
    print(any(f[2] == "raises" for f in prof.stats),
          any("builtins.max" in f[2] for f in prof.stats),
          sys.monitoring.get_tool(sys.monitoring.PROFILER_ID))
