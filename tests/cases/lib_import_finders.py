import importlib, importlib.util, sys
class Finder:
    tries = 0
    def find_spec(self, fullname, path, target=None):
        if fullname in ('xyzfixture', 'xyzfixture.nested'):
            return importlib.util.spec_from_loader(fullname, self, is_package='.' not in fullname)
    def create_module(self, spec):
        return None
    def exec_module(self, module):
        print('init', module.__name__, module.__package__, module.__loader__ is self, sys.modules[module.__name__] is module)
        if '.' in module.__name__:
            self.tries += 1
            if self.tries == 1:
                raise ImportError("try again")
            module.answer = 42
    def invalidate_caches(self):
        print('cleared')

finder = Finder()
sys.meta_path.insert(0, finder)
try:
    root = importlib.import_module('xyzfixture')
    print(importlib.util.find_spec('xyzfixture.nested').name)
    try:
        importlib.import_module('xyzfixture.nested')
    except ImportError:
        print('xyzfixture.nested' in sys.modules)
    nested = importlib.import_module('xyzfixture.nested')
    print(root.nested.answer, nested is importlib.import_module(nested.__name__))
    importlib.invalidate_caches()
finally:
    sys.meta_path.remove(finder)
