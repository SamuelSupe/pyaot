import attrs, json, six
from dateutil.parser import isoparse
from dateutil.relativedelta import relativedelta

@attrs.define
class Subscription:
    name: str = attrs.field(converter=six.ensure_str)
    start: object = attrs.field(converter=isoparse)
    months: int = attrs.field(converter=int, validator=attrs.validators.ge(1))

    @property
    def expires(self):
        return self.start + relativedelta(months=self.months)

rows = [Subscription(**x) for x in json.loads('[{"name":"basic","start":"2024-01-31T12:00:00Z","months":1},{"name":"pro","start":"2024-02-29T04:30:00+08:00","months":"12"}]')]
print(json.dumps({r.name:r.expires.isoformat() for r in rows}, sort_keys=True))
