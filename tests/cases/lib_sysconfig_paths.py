import io
import sys
import sysconfig
import os
from sysconfig import get_path, get_paths, get_config_var, get_config_vars
import _imp

print(sysconfig.get_default_scheme(), sysconfig.get_python_version())
print([sysconfig.get_preferred_scheme(k) for k in ('user','prefix','home')])
print(sysconfig.get_path_names())
for scheme in ('posix_prefix', 'posix_home', 'posix_venv', 'posix_user'):
    values = {key:'/opt/local' for key in ('base','platbase','installed_base','installed_platbase','userbase')}
    expanded = get_paths(scheme, vars=values)
    print(scheme, expanded['purelib'], expanded['scripts'], expanded['data'])
    print(get_path('platlib', scheme, expand=False))
print(get_config_vars('py_version_short','Py_DEBUG','Py_GIL_DISABLED','SIZEOF_VOID_P','no-such-key'))
print(get_config_vars() is get_config_vars(), get_config_var('prefix') == os.path.normpath(sys.prefix))
old = sys.prefix
try:
    sys.prefix = '/opt/relocated'
    print(get_path('scripts', scheme='posix_prefix'), get_config_var('prefix'))
finally:
    sys.prefix = old
print(get_config_var('prefix') == os.path.normpath(old))
print(sysconfig.parse_config_h(io.StringIO('#define MAX 22\n/* #undef NONE */\n#define STR "x"\n')))
print(_imp.is_builtin('sys'), _imp.is_builtin('not_present'), _imp.lock_held())
_imp.acquire_lock()
try:
    print(_imp.lock_held())
finally:
    _imp.release_lock()
print(_imp.lock_held())
