d = {'a': 1, 'b': 2}
k, i = d.keys(), d.items()
print(k == {'a','b'}, k == ['a','b'], {'a'} < k, k >= {'a','b'}, k.isdisjoint('xy'))
print(sorted(k - ['a']), sorted('xyz' | k), sorted(['a','c'] - k), sorted(k ^ ['a','c','c']))
print(sorted(i & [('a',1),('b',3)]), i == {('a',1),('b',2)})
d['c'] = 9
print(list(k),list(i),k.mapping['c'],i.isdisjoint([('b',1)]))
x,y = {'a': [],'b': 2}, {'a': []}
print(y.items() <= x.items(), x.items() == y.items(), sorted(y.items() ^ x.items()))
print(('a',[]) in x.items(),['a', []] in x.items())
def source():
    yield 'b'
    raise AssertionError("not short circuited")
print(k.isdisjoint(source()), {'b'}.isdisjoint(source()))
for o in [i, k]:
    try: hash(o)
    except TypeError: print(type(o).__name__)
try: [] in k
except TypeError as e: print(type(e).__name__)
