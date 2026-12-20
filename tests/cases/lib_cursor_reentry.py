from itertools import pairwise, groupby
class R:
    i=0
    def __iter__(self): return self
    def __next__(self):
        self.i+=1
        if self.i==2: return next(it)
        return self.i
it = pairwise(R())
print(next(it),next(it))
calls = []
def key(n):
    calls.append(n)
    if n==4: list(g)
    return n//3
for k,g in groupby(range(8),key):
    print(k,list(g))
print(calls)
def apply(n):
    if n==1:
        print("reentered",next(z))
    return n
it=map(apply,range(1,10))
z=zip(it,it)
print(list(z))

