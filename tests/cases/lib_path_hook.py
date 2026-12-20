import importlib
import importlib.util
import sys
import pkgutil
import os

events = []
class Finder:
    def __init__(self, root):
        self.root = root
    def find_spec(self, fullname, target=None):
        if fullname in ('in_memory_plugin', 'in_memory_plugin.tools'):
            return importlib.util.spec_from_loader(fullname, self, is_package='.' not in fullname)
    def create_module(self, spec):
        return None
    def exec_module(self, module):
        events.append(module.__name__)
        if module.__name__ == 'in_memory_plugin':
            module.__path__ = ['app:sub']
        else:
            module.answer = 42
    def iter_modules(self, prefix):
        if self.root == 'app:sub':
            yield prefix+'tools', False
        else:
            yield prefix+'in_memory_plugin', True

def hook(root):
    if root not in ('app:plugins', 'app:sub'):
        raise ImportError
    return Finder(root)

sys.path_hooks.insert(0, hook)
sys.path.insert(0, 'app:plugins')
entry = list(pkgutil.iter_modules(['app:plugins']))[0]
print(entry.name, entry.ispkg, entry.module_finder is pkgutil.get_importer('app:plugins'))
import in_memory_plugin
from in_memory_plugin import tools
print(events, tools.answer)
print([(m.name, m.ispkg) for m in pkgutil.walk_packages(['app:plugins'])])
print([f.root for f in pkgutil.iter_importers('in_memory_plugin.tools')])
print(pkgutil.resolve_name('in_memory_plugin.tools:answer', strict=True))
try:
    pkgutil.resolve_name('in_memory_plugin.tools.answer', strict=True)
except ValueError:
    print('strict')
print(pkgutil.extend_path(('fixed',), 'in_memory_plugin'))
importlib.invalidate_caches()
print(pkgutil.get_importer('app:plugins') is not entry.module_finder)
