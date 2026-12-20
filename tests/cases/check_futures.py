"""The first string does not terminate the permitted future block."""
from __future__ import annotations
from __future__ import division as flag
print(annotations, flag.getMandatoryRelease())
class A:
    a: Something
print(A.__annotations__)
def f(x: A) -> list[A]: return [x]
print(f.__annotations__)
