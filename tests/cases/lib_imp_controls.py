import _imp


class Index:
    def __index__(self):
        return 1


for value in (-1, Index(), 0, 1 << 50, None):
    try:
        print(_imp._override_frozen_modules_for_tests(value),
              _imp.is_frozen('unknown_application_module'))
    except Exception as exc:
        print(type(exc).__name__)
try:
    _imp._override_multi_interp_extensions_check(1)
except Exception as exc:
    print(type(exc).__name__, str(exc))

_imp.acquire_lock()
_imp.acquire_lock()
print(_imp.lock_held())
_imp.release_lock()
print(_imp.lock_held())
_imp.release_lock()
print(_imp.lock_held())
try:
    _imp.release_lock()
except Exception as exc:
    print(type(exc).__name__)
