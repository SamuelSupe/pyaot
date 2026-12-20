"""Native stack location handling with a shared filter and output policy."""
import _py_warnings as _policy
from _native_warnings import warn
from _py_warnings import (
    _filters_mutated_lock_held, _warnings_context, filters,
    defaultaction as _defaultaction, onceregistry as _onceregistry,
)

_acquire_lock = _policy._lock.acquire
_release_lock = _policy._lock.release
if _policy._wm is None:
    _policy._set_module(_policy)
    _policy._setup_defaults()


def warn_explicit(message, category, filename, lineno, module=None, registry=None,
                  module_globals=None, source=None):
    if isinstance(module_globals, dict) and '__spec__' in module_globals:
        spec = module_globals['__spec__']
        if module_globals.get('__loader__') is None and module_globals.get('__name__') != '__main__':
            problem = 'Module globals is missing a __spec__.loader'
            if spec is None:
                raise ValueError(problem)
            try:
                loader = spec.loader
            except AttributeError:
                raise AttributeError(problem) from None
            if loader is None:
                raise ValueError(problem)
    return _policy.warn_explicit(message, category, filename, lineno, module, registry,
                                 module_globals, source)
