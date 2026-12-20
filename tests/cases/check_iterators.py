from itertools import chain, islice, count, repeat, groupby, accumulate, zip_longest, permutations, combinations, cycle, product, tee, batched
from functools import lru_cache, reduce, partial, cmp_to_key
print(list(islice(count(5, 3), 2, 9, 2)))
print(list(chain.from_iterable(([1], (2,3), repeat(7, 2)))))
print([(k, ''.join(g)) for k,g in groupby('AAABBA')])
print(list(batched(range(5), 2)), list(accumulate(range(5))))
print(list(zip_longest('ab', '123', fillvalue='?')))
print(list(permutations([1,2,3], 2)), list(combinations('abc', 2)))
print(list(product('ab', repeat=2)), list(islice(cycle('ab'), 5)))
a,b = tee(range(4))
print(next(a), list(b), list(a))
print(reduce(lambda a,b:a+b, [1,2,3], initial=10))
print(partial(pow, 2)(6))
print(sorted([3,4,1], key=cmp_to_key(lambda x,y:y-x)))
@lru_cache(maxsize=8)
def fib(n):
    return n if n<2 else fib(n-1)+fib(n-2)
print(fib(10), fib.cache_info())
