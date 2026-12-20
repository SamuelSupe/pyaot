from typing import NamedTuple, TypedDict, NotRequired, Required, ReadOnly, is_typeddict, overload, get_overloads, clear_overloads
class Point(NamedTuple):
    x: int
    y: int = 4
    @property
    def total(self):
        return self.x + self.y
p = Point(3)
print(p, p.total, p._asdict(), Point.__annotations__, isinstance(p,tuple))
Other = NamedTuple('Other', [('x', str),('y', bool)])
print(Other('a', True), Other.__annotations__)
class Profile(TypedDict, total=False):
    name: Required[str]
    age: int
    kind: ReadOnly[str]
class Admin(Profile):
    scopes: list[str]
    note: NotRequired[str]
print(sorted(Admin.__required_keys__), sorted(Admin.__optional_keys__), sorted(Admin.__readonly_keys__))
print(Admin(name='a',scopes=[]),is_typeddict(Admin),is_typeddict(dict))
try: isinstance({}, Admin)
except TypeError: print('no runtime check')
@overload
def pick(x: str) -> int: ...
@overload
def pick(x: int) -> bool: ...
def pick(x):
    return bool(x)
print([fn.__annotations__['return'].__name__ for fn in get_overloads(pick)])
clear_overloads()
print(get_overloads(pick))
