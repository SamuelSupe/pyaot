from enum import Enum, IntEnum, StrEnum, Flag, IntFlag, auto, unique
class Color(Enum):
    RED = auto()
    BLUE = 2
    AZURE = 2
    GREEN = auto()
print(Color, len(Color),repr(Color.RED), str(Color.BLUE), Color.GREEN.value)
print(Color.AZURE is Color.BLUE, Color(2) is Color['AZURE'], list(Color.__members__), [v.name for v in Color])
print(Color.RED in Color, 2 in Color, 5 in Color)
for fn in [lambda: Color(99),lambda: unique(Color),lambda: setattr(Color,'RED', 1),lambda: delattr(Color,'RED')]:
    try: fn()
    except Exception as e: print(type(e).__name__)
class Rank(IntEnum):
    GOOD = 1
    BEST = auto()
print(Rank.BEST,repr(Rank.GOOD),Rank.BEST==2,Rank.GOOD+1,Rank.BEST>Rank.GOOD,{2:7}[Rank.BEST])
class Mode(StrEnum):
    READ_ONLY = auto()
    WRITE = 'w'
print(Mode.READ_ONLY, Mode.WRITE.value,Mode.READ_ONLY.upper(),Mode('w') is Mode.WRITE)
class Bits(Flag):
    R = auto()
    W = auto()
    X = auto()
flags = Bits.R | Bits.X
print(flags,repr(flags), Bits.R in flags, Bits.W in flags, list(flags), ~flags)
print(bool(Bits(0)),len(flags),Bits(5) is flags)
class Permission(IntFlag):
    R = 1
    W = 2
print(Permission.R | 2, repr(Permission(3)), (~Permission.W).name)
Dynamic = Enum("Dynamic","ONE TWO THREE",start=2)
print(Dynamic.ONE.value, Dynamic(4),Dynamic.__name__)
class Code(Enum):
    GOOD = 200, 'ok'
    BAD = 400, 'bad'
    def __init__(self, num, msg):
        self.num = num
        self.msg = msg
print(Code.BAD.msg, Code.GOOD.value)
