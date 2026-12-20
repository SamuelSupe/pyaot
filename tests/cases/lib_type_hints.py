from __future__ import annotations
import typing as t
from typing import get_type_hints as hints, Annotated, Optional, ClassVar, Literal
import annotationlib as al
class Parent:
    one: int
    flag: ClassVar[bool]
class Child(Parent):
    one: str
    node: Child | None
    table: list[dict[str, "Child"]]
    count: Annotated[int, 'items', 35]
    kind: Literal["small","large"]
print(hints(Child), hints(Child, include_extras=True))
def load[T](name: str, data: list[T], default: Optional[Child]) -> 'tuple[Child, T]': ...
a=hints(load)
print(a,a["data"].__args__[0] is load.__type_params__[0])
def forward(x: NotDefined) -> 'str': ...
try: hints(forward)
except NameError as e: print(e.name)
print(hints(forward,localns={'NotDefined':float}))
print(al.ForwardRef('dict[str, list[Child]]').evaluate(globals=globals()))
@t.no_type_check
def loose(x: Who): pass
print(hints(loose))

