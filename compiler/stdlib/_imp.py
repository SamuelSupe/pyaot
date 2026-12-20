"""Import helpers for statically linked modules."""
import sys
from _thread import RLock

_lock = RLock()


def acquire_lock():
    _lock.acquire()


def release_lock():
    if not _lock._is_owned():
        raise RuntimeError('not holding the import lock')
    _lock.release()


def lock_held():
    return _lock.locked()


def extension_suffixes():
    # Input modules are Python source or built-in Rust implementations.
    return []


def is_builtin(name, /):
    if not isinstance(name, str):
        raise TypeError('module name must be a string')
    if name in ('sys', 'builtins'):
        return -1
    return int(name in sys.builtin_module_names)


def create_builtin(spec, /):
    if is_builtin(spec.name):
        from importlib.machinery import BuiltinImporter
        return BuiltinImporter.create_module(spec)


def exec_builtin(module, /):
    # Native builtins finish initialization during create_builtin.
    return 0


def is_frozen(name, /):
    # Linked native initializers contain no frozen Python bytecode.
    return False


def _frozen_module_names():
    return []


def find_frozen(name, /, *, withdata=False):
    return None


def get_frozen_object(name, data=None, /):
    raise ImportError(f'No such frozen object named {name!r}')


def is_frozen_package(name, /):
    raise ImportError(f'No such frozen object named {name!r}')


# This VM has no frozen bytecode or subinterpreters. A frozen-module policy
# change is valid, but it cannot add modules to an empty frozen registry.
_frozen_override = 0


def _override_value(value):
    from operator import index
    value = index(value)
    if not -(1 << 31) <= value < (1 << 31):
        raise OverflowError("Python int too large to convert to C int")
    return value


def _override_frozen_modules_for_tests(override, /):
    global _frozen_override
    _frozen_override = _override_value(override)


def _override_multi_interp_extensions_check(override, /):
    _override_value(override)
    raise RuntimeError("_imp._override_multi_interp_extensions_check() "
                       "cannot be used in the main interpreter")
