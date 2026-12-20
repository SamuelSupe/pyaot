from itertools import *
for f, args in [(chain.from_iterable, (1,)),(pairwise,(1,)),(zip_longest,([],2)),(accumulate,(0,)),(groupby,(0,)),(islice,([],0,4,0)),(cycle,(0,)),(batched,([],0)),(filterfalse,(None,5)),(compress,([],None))]:
    try: f(*args)
    except (TypeError,ValueError) as exc: print(f.__name__,type(exc).__name__)
print(list(accumulate(range(4), initial=10)), list(batched(range(5),2)))
print(list(zip_longest("ab", "xyz",fillvalue=42)), list(compress("abc",[0,1,0])))
c = count(1.25, 2.0)
print(c, list(islice(c, 1, 3, 50)))
print(c, repeat(object='x', times=-2))
print(list(islice(count(1,1j), 3)))
class C(chain):
    def __init__(self,*values, tag=None): self.tag = tag
t = C([1],[2],tag='c')
print(t.tag,list(t),type(C.from_iterable([])) is C)

