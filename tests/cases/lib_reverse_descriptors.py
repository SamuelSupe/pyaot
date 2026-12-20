"""Reverse descriptors, base overrides, iterator state and mutations."""
def show(obj):
    direct = obj.__reversed__()
    reverse = reversed(obj)
    print(type(obj).__name__, type(direct).__name__, type(reverse).__name__,
          list(direct), list(reverse))

d = {'gone': 0, 'first': 2, 'second': 3}
del d['gone']
d['third'] = 4
for data in (d, frozendict(d), d.keys(), d.values(), d.items(), [1, 2, 3]):
    show(data)

class CustomDict(dict):
    def __iter__(self):
        raise AssertionError('base dict iterator must read native storage')
    def __reversed__(self):
        return iter(['override'])

class CustomList(list):
    def __len__(self):
        return 0
    def __getitem__(self, key):
        raise AssertionError('base list iterator must read native storage')

mapping = CustomDict(d)
print(list(reversed(mapping)), list(dict.__reversed__(mapping)))
print(list(reversed(CustomList([3, 5, 7]))))
it = d.items().__reversed__()
print(next(it))
d['second'] = 42
print(next(it))
del d['first']
try:
    next(it)
except RuntimeError as exc:
    print(type(exc).__name__, str(exc))
else:
    raise AssertionError('mutated dictionary was not detected')
