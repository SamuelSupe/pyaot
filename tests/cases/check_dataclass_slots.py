from dataclasses import dataclass, field, fields, KW_ONLY, InitVar, asdict, astuple, replace, make_dataclass
from typing import ClassVar
@dataclass(slots=True)
class Record:
    id: int
    source: ClassVar[str] = 'file'
@dataclass(slots=True)
class Job(Record):
    active: InitVar[bool]
    status: str = field(init=False)
    _: KW_ONLY
    seen: list = field(default_factory=list, metadata={'m':1}, doc='observations')
    def __post_init__(self,active):
        self.status = 'ready' if active else 'waiting'
a = Job(3,True)
print(a, hasattr(a,'__dict__'), Job.__slots__, Job.__match_args__)
print([(f.name,f.kw_only,dict(f.metadata),f.doc) for f in fields(Job)])
print(asdict(a),astuple(a))
try: replace(a,id=4)
except TypeError: print('requires active')
print(replace(a,id=5,active=False))
try: Job(1,True,[4])
except TypeError: print('keyword only')
Frozen = make_dataclass('Frozen', [('x',int),('y',int,field(default=9))], frozen=True, slots=True)
f = Frozen(7)
print(f,replace(f,y=2),f==Frozen(7),Frozen.__dataclass_params__.slots)
try: f.y = 8
except AttributeError as e: print(type(e).__name__)
