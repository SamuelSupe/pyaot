import attrs
@attrs.define
class Box:
    x: int
print(attrs.asdict(Box(42)))
