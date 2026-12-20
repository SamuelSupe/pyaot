import attrs
import attr
from attrs import converters, validators

def scale(v, instance, field):
    return int(v) * instance.multiplier + field.metadata['extra']

@attrs.define
class Reading:
    multiplier: int = attrs.field(converter=int)
    value: int = attrs.field(converter=attrs.Converter(scale, takes_self=True, takes_field=True),
                            metadata={'extra':2}, validator=validators.ge(0))
    tags: list = attrs.field(factory=list)
    name: str = attrs.field(kw_only=True, converter=converters.pipe(str, str.strip))
    score: int = attrs.field(init=False)

    @score.default
    def init_score(self):
        return self.value * 2

    def __attrs_post_init__(self):
        self.tags.append(self.name)

r = Reading('3', '6', name='  first  ')
print(r, attrs.asdict(r))
r.value = '4'
print(r.value, r.score)
try:
    r.value = '-1'
except ValueError:
    print('invalid', r.value)
with validators.disabled():
    item = Reading('2', '-5', name='negative')
print(item.value, item.tags)
try:
    attrs.validate(item)
except ValueError:
    print('validated')
@attr.s(auto_attribs=True)
class Event:
    value: int
    children: list = attr.ib(factory=list)

e = Event(3)
e.children.append(e)
print(e, Event(4))
