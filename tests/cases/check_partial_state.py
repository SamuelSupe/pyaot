import pickle,copy,functools
from functools import Placeholder as _
p=functools.partial(int,base=16)
p.foo=p
for proto in range(6):
    q=pickle.loads(pickle.dumps(p,proto))
    print(q('1b'),q.foo is q,q.func is int,q.keywords)
r=functools.partial(pow,_,3)
print(pickle.loads(pickle.dumps(r))(4))
print(copy.copy(r)(2),copy.deepcopy(r)(3))
for state in [[],(17,(2,),{},None),(int,(1,),[],None),(pow,(_,),{},None)]:
    try:r.__setstate__(state)
    except Exception as e:print(type(e).__name__)
r.__setstate__((max,(2,7,5),None,{'hidden':1}))
print(r(),r.hidden)

