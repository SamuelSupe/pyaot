import importlib, importlib.util, sys
import refreshable.renew as mod

previous = mod.version
mod.remains = object()
mark = mod.remains
print(mod.visits, importlib.reload(mod) is mod, mod.visits, previous is mod.version)
print(previous(), mod.remains is mark, mod.__package__, mod.__spec__.name)
mod.fail = True
try:
    importlib.reload(mod)
except RuntimeError as e:
    print(str(e), sys.modules[mod.__name__] is mod)
mod.fail = False
print(importlib.reload(mod).visits)
del sys.modules[mod.__name__]
try:
    importlib.reload(mod)
except ImportError as e:
    print(e.name)
try:
    importlib.reload(object())
except TypeError as e:
    print(str(e))

class Source:
    def find_spec(self, fullname, path, target=None):
        if fullname == "reload_test_dynamic":
            print("target", target is sys.modules.get(fullname), target is not None)
            return importlib.util.spec_from_loader(fullname, self)
    def create_module(self, spec):
        return None
    def exec_module(self, module):
        module.x = getattr(module, "x", 0) + 1

finder = Source()
sys.meta_path.insert(0, finder)
try:
    dynamic = importlib.import_module("reload_test_dynamic")
    print(dynamic.x, importlib.reload(dynamic).x)
finally:
    sys.meta_path.remove(finder)
