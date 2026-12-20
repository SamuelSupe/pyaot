from boltons.iterutils import chunked,split,unique,pairwise,flatten,windowed,partition,remap
print(chunked(list(range(8)),3),split(['a',None,'b','c',None]))
print(unique('abcba'),pairwise(range(4)),flatten([1,[2,3],[[4]]]))
print(windowed('abcde',3),partition(range(7),lambda x:x%2))
print(remap({'A':[1,2],'B':{'C':3}},visit=lambda p,k,v:(k,v*10) if isinstance(v,int) else True))
