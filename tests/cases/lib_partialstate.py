from functools import partial, Placeholder as slot, cmp_to_key
import pickle, inspect, gc
class P(partial): pass
def f(*args, **kw):
    return args, kw
p=P(f, slot, 0)
q=P(p, slot, 1, 2)
print(q.args,q(-2),type(pickle.loads(pickle.dumps(p))).__name__)
q.tag='persist'
print(pickle.loads(pickle.dumps(q)).tag)
class Key(str):
    active=False
    def __hash__(self):
        if self.active:
            Key.active=False
            p.__setstate__((f,('new',),{'next':1},{}))
            gc.collect()
        return str.__hash__(self)
values={Key('then'):4}
Key.active=True
print(p('old',**values),p())
class Sort:
    key=cmp_to_key
key=Sort().key(lambda a,b: b-a)
print(sorted([1,3,2],key=key),key(obj=3).obj,inspect.signature(key),inspect.signature(cmp_to_key))

