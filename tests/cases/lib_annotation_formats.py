from annotationlib import Format, get_annotations
from typing import get_type_hints, evaluate_forward_ref

def make():
    Local = bytes
    def parse(x: int, y: missing | Local, z: tuple[Local, str] | missing) -> list[Local]: ...
    return parse
parse = make()
print(get_annotations(parse, format=Format.STRING))
a = get_annotations(parse, format=Format.FORWARDREF)
print(a['x'], a['return'], evaluate_forward_ref(a['y'], format=Format.STRING))
print(a['y'].evaluate(locals={'missing': str}), a['z'].evaluate(locals={'missing': float}))
missing = str
print(get_type_hints(parse))

class Only:
    @property
    def __annotate__(self): return parse.__annotate__
print(get_annotations(Only()))
class C:
    inner = list
    v: inner[str]
print(C.__annotations__, hasattr(C(), '__annotations__'))
print(C.__annotations__ is C.__annotations__)
C.__annotations__ = {'ok': bool}
print(C.__annotations__, C.__annotate__, hasattr(C(), '__annotations__'))

