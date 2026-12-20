import importlib.abc, importlib.util as util
import sys
import types

events = []

class Native(importlib.abc.Loader):
    def exec_module(self, module):
        events.append(module.__name__)
        module.data = ['eager']
        module.answer = 42
        module.cached = module.answer * 2

class Finder(importlib.abc.MetaPathFinder):
    def find_spec(self, name, path, target=None):
        if name == 'deferred_example':
            return util.spec_from_loader(name, util.LazyLoader(Native()))

finder = Finder()
sys.meta_path.insert(0, finder)
try:
    module = importlib.import_module('deferred_example')
    print(len(events), module is sys.modules['deferred_example'])
    saved = []
    module.data = saved
    print(len(events), module.answer, module.cached, module.data is saved)
    print(events, type(module) is types.ModuleType)
finally:
    sys.meta_path.remove(finder)
    sys.modules.pop('deferred_example', None)

loader = util.LazyLoader.factory(Native)()
spec = util.spec_from_loader('later', loader)
m = util.module_from_spec(spec)
loader.exec_module(m)
del m.answer
print(hasattr(m, 'answer'), m.cached, events)

class Replace(Native):
    def exec_module(self, module):
        sys.modules[module.__name__] = types.ModuleType('other')

loader = util.LazyLoader(Replace())
spec = util.spec_from_loader('replaced', loader)
m = util.module_from_spec(spec)
loader.exec_module(m)
try:
    print(m.answer)
except ValueError as exc:
    print(type(exc).__name__)
finally:
    sys.modules.pop('replaced', None)
