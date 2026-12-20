from itertools import product, permutations, combinations, combinations_with_replacement, islice
for p in (product("abc","de",repeat=2),permutations("abc",2),combinations("abcd",3),combinations_with_replacement("ab",3)):
    first=next(p)
    data=list(p)
    print(type(p).__name__,first,len(data),data[-1])
print(list(permutations([],0)),list(product(123,repeat=0)))
print(len(next(product(range(1),repeat=2000))))
print(sum(next(combinations_with_replacement([1],3000))))

