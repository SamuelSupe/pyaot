import importlib.abc as abc
import importlib.util as util
import importlib.machinery as ma
import refreshable
import os
from pathlib import Path

pkg_spec = util.find_spec('refreshable')
print(isinstance(pkg_spec, ma.ModuleSpec), pkg_spec.submodule_search_locations is refreshable.__path__)
module_path = Path(refreshable.__file__).parent / 'renew.py'
spec = util.spec_from_file_location('renew_alias', module_path)
other = util.spec_from_loader(spec.name, spec.loader)
print(type(spec.loader).__name__, isinstance(spec.loader, abc.SourceLoader), spec == other)
copy = util.module_from_spec(spec)
spec.loader.exec_module(copy)
print(copy.version(), copy.version.__module__, copy.__name__, copy.__file__ == spec.origin)
finder = ma.FileFinder(str(module_path.parent), (ma.SourceFileLoader, ma.SOURCE_SUFFIXES))
target = finder.find_spec('refreshable.renew')
print(target.name, target.parent, target.has_location, target.origin == spec.origin)
loaded = util.module_from_spec(target)
target.loader.exec_module(loaded)
print(loaded.version(), loaded.version is copy.version)
print(ma.PathFinder.find_spec('refreshable.renew', refreshable.__path__).name)
print(ma.PathFinder.find_spec('refreshable.renew', []) is None)
print(repr(util.decode_source(b'# coding: latin-1\r\nname = "\xe9"\r')))
print(repr(util.decode_source(b'\xef\xbb\xbfpass\r')))
for name in ['image.png', 'script.py']:
    print(util.spec_from_file_location('test', name) is None)

class Broken:
    def exec_module(self, module):
        pass

try:
    util.module_from_spec(util.spec_from_loader('broken', Broken()))
except ImportError as ex:
    print(type(ex).__name__)
