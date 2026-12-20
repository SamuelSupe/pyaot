from types import GenericAlias
from typing import TypeVar, Unpack
import pickle, copy, weakref
T = TypeVar('T')
alias = tuple[bool, *tuple[T, ...], str]
for obj in (alias, alias[bytes], tuple[Unpack[tuple[*tuple[int, ...]]]]):
    print(obj, obj.__parameters__)
    print(copy.copy(obj) == obj, copy.deepcopy(obj) == obj)
    for protocol in (0, 2, pickle.HIGHEST_PROTOCOL):
        stored = pickle.loads(pickle.dumps(obj, protocol))
        print(stored == obj, stored.__args__ == obj.__args__)
type Result[U] = U | ValueError
print(Result[int], Result.__value__)
p = list[str]
items = p()
p.append(items, 'ok')
print(p.__name__, p.__len__(items), p.__getitem__(items, 0), weakref.ref(p)() is p)
print(sorted({'__origin__', '__parameters__', '__args__', '__unpacked__'} & set(dir(p))))
print(dict[str, int].fromkeys('ab', 2))

