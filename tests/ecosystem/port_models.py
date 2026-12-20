import attrs
import inspect
import copy
import pickle
from functools import cached_property

@attrs.frozen(order=True, cache_hash=True)
class Key:
    region: str = attrs.field(converter=str.upper)
    priority: int = attrs.field(default=1, validator=attrs.validators.ge(1))
    _tag: str = attrs.field(alias='label', default='', kw_only=True, repr=False, eq=False)

    @cached_property
    def label(self):
        return f"{self.region}-{self.priority}"

a = Key('us', 2, label='a')
b = Key('US', label='b', priority=2)
print(a, a == b, a <= b, a > Key('uk'), a.label, a.label)
print(hash(a) == hash(b), len({a,b}), {a:1}[b])
print(attrs.asdict(a), attrs.astuple(a), attrs.fields(Key).priority.name)
print(attrs.evolve(a, priority=5), copy.replace(a, region='cn'))
print(list(inspect.signature(Key).parameters))
print(pickle.loads(pickle.dumps(a)) == b, copy.deepcopy(a).label)
for operation in (lambda: Key('x', 0), lambda: setattr(a,'priority',0), lambda: Key('x', mystery=1)):
    try:
        operation()
    except Exception as exc:
        print(type(exc).__name__)
