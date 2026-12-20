import sys
def descend(n):
    if not n: return 0
    return 1 + descend(n-1)
class Limit:
    def __index__(self): return 3200
original=sys.getrecursionlimit()
sys.setrecursionlimit(Limit())
print(sys.getrecursionlimit(), descend(2700))
try:
    descend(3500)
except RecursionError:
    print("overflow")
print(descend(8))
for x in (0, -1, 1, 1 << 33, "700", 3.14):
    try: sys.setrecursionlimit(x)
    except Exception as e: print(type(e).__name__)
print(sys.getrecursionlimit())
sys.setrecursionlimit(original)

