import profile
import trace
import sys
import pstats

def loop(n):
    total = 0
    for i in range(n):
        total += i
    return total

tr = trace.Trace(count=1, trace=0)
print(tr.runfunc(loop, 4))
print(sorted((line - loop.__code__.co_firstlineno, count)
             for (path, line), count in tr.results().counts.items()
             if path == loop.__code__.co_filename))
pr = profile.Profile()
print(pr.runcall(loop, 6))
stats = pstats.Stats(pr)
print([vals[:2] for name, vals in stats.stats.items() if name[2] == "loop"])
print(sys.gettrace(), sys.getprofile())
