from dataclasses import dataclass, field, fields, asdict, astuple, replace, FrozenInstanceError

@dataclass(order=True, frozen=True)
class Item:
    key: int
    name: str = 'new'
    labels: list = field(default_factory=list, compare=False)

a = Item(1)
b = replace(a, key=2, labels=['b'])
print(a, b, a < b, a == Item(key=1))
print(asdict(b), astuple(a), [f.name for f in fields(Item)])
print(Item(2).labels is a.labels)
try:
    a.key = 2
except FrozenInstanceError:
    print('frozen')

match a:
    case Item(1, 'new'):
        print('match')
