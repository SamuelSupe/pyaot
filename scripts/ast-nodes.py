"""Update AST node metadata from the CPython 3.15.3 reference environment."""
import _ast
import re
import sys
from pathlib import Path

assert sys.version_info[:3] == (3, 15, 3)
path = Path(__file__).resolve().parents[1] / "compiler/stdlib/_ast.py"
marker = "# Set field types after forward references have been defined."
prefix = path.read_text(encoding='utf8').split(marker)[0]
names = re.findall(r'^class (\w+)\(', prefix, flags=re.M)


def spelling(typ):
    if isinstance(typ, type):
        return typ.__name__
    return str(typ).replace('ast.', '')


metadata = [marker, '# Regenerate in the reference environment with scripts/ast-nodes.py.']
abstract = ['AST']
for name in names:
    cls = getattr(_ast, name)
    metadata.append(f'{name}.__doc__ = {cls.__doc__!r}')
    if _ast._is_abstract(cls):
        abstract.append(name)
        continue
    types = ', '.join(f'{key!r}: {spelling(typ)}'
                      for key, typ in cls._field_types.items())
    metadata.append(f'{name}._field_types = {name}.__annotations__ = {{{types}}}')
metadata.append('_abstract = frozenset((' + ', '.join(abstract) + '))')
path.write_text(prefix + '\n'.join(metadata) + '\n', encoding='utf8')
