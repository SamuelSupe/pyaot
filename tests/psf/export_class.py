"""Refresh the fixed operator templates in CPython test_class.py.

Used only when updating fixtures. The reference still constructs its own
methods with exec. No source supplied by the application reaches this script.
"""
import ast
from pathlib import Path
import sys
import textwrap

root = Path(sys.argv[1])
tree = ast.parse((root / 'test/test_class.py').read_text())
names = {'testmeths', 'method_template', 'statictests'}
values = {node.targets[0].id: ast.literal_eval(node.value)
          for node in tree.body if isinstance(node, ast.Assign)
          and isinstance(node.targets[0], ast.Name) and node.targets[0].id in names}
source = values['statictests'] + ''.join(
    values['method_template'] % method for method in values['testmeths'])
methods = ast.parse(source).body
if not all(isinstance(node, ast.FunctionDef) for node in methods):
    raise ValueError("class template contains non-function code")
out = ['"""Fixed names and bodies from test_class.py."""', '', '',
       'def build(trackCall):', textwrap.indent(source, '    ').rstrip(),
       '    return {']
out.extend(f"        {fn.name!r}: {fn.name}," for fn in methods)
out.append('    }')
dest = root / 'test/_linked_cases/class_methods.py'
dest.parent.mkdir(exist_ok=True)
dest.write_text('\n'.join(out) + '\n')
