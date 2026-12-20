from collections.abc import Sequence, Mapping
class Probe(Sequence):
    def __len__(self):
        return 2**30
    def __getitem__(self, i):
        print("read", i)
        return i
    def __iter__(self):
        raise AssertionError("wildcard consumed the iterable")
for source in [range(2**30), Probe()]:
    match source:
        case [first, second, *_, last]:
            print(first, second, last)
class Table(dict):
    def get(self, name, default):
        print("get", name)
        return 7
match Table(foo=None):
    case {"foo": item}:
        print(item)
class MyList(list, Mapping):
    pass
class MyDict(dict, Sequence):
    pass
for obj in [MyDict(a=1), MyList([3])]:
    match obj:
        case {}: print("map")
        case [_]: print("sequence")

