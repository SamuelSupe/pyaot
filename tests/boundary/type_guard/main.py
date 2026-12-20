import typing as t
from typing import TYPE_CHECKING as checking

constant = 42
if t.TYPE_CHECKING:
    import static_analysis
if checking:
    from static_analysis import helper
print(constant)
