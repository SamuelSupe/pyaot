"""Import and reload modules whose native initializers have been linked."""
import sys
from builtins import __import__
from _native_importlib import (
    import_module as _import_module, invalidate_caches as _invalidate_caches, _find_spec,
    _run_linked, _resource_names, _resource, _module_names,
)

__all__ = ['__import__', 'import_module', 'invalidate_caches', 'reload']
_reloading = {}


def invalidate_caches():
    _invalidate_caches()
    metadata = sys.modules.get("importlib.metadata")
    finder = getattr(metadata, 'MetadataPathFinder', None)
    if finder is not None:
        finder.invalidate_caches()


def import_module(name, package=None):
    """Import an absolute module or resolve a relative name against package."""
    return _import_module(name, package)


def reload(module):
    """Re-run an initializer in its existing namespace, retaining other names."""
    try:
        name = module.__spec__.name
    except AttributeError:
        try:
            name = module.__name__
        except AttributeError:
            raise TypeError('reload() argument must be a module') from None
    if sys.modules.get(name) is not module:
        raise ImportError(f'module {name} not in sys.modules', name=name)
    if name in _reloading:
        return _reloading[name]
    _reloading[name] = module
    try:
        parent = name.rpartition('.')[0]
        if parent and parent not in sys.modules:
            raise ImportError(f'parent {parent!r} not in sys.modules', name=parent)
        path = sys.modules[parent].__path__ if parent else None
        spec = _find_spec(name)
        if spec is None:
            for finder in list(sys.meta_path):
                find = getattr(finder, 'find_spec', None)
                if find is not None:
                    spec = find(name, path, module)
                    if spec is not None:
                        break
        module.__spec__ = spec
        if spec is None:
            raise ModuleNotFoundError(f'spec not found for the module {name!r}', name=name)
        module.__name__ = spec.name
        module.__loader__ = spec.loader
        module.__package__ = spec.parent
        if spec.submodule_search_locations is not None:
            module.__path__ = spec.submodule_search_locations
        if spec.has_location:
            module.__file__ = spec.origin
        if spec.loader is None:
            if spec.submodule_search_locations is None:
                raise ImportError('missing loader', name=name)
        elif hasattr(spec.loader, 'exec_module'):
            spec.loader.exec_module(module)
        elif spec.origin != 'built-in' and spec.submodule_search_locations is None:
            raise ImportError('loader cannot execute module', name=name)
        return sys.modules[name]
    finally:
        _reloading.pop(name, None)
