import sys
import types
print(sys.get_lazy_imports(),sys.get_lazy_imports_filter())
print(type(sys.stdlib_module_names).__name__,{'abc','decimal','math','_socket'} <= sys.stdlib_module_names)
events=[]
def allow(parent, name, fields):
    if parent == '__main__':
        events.append((name,fields))
        return name not in ('sys','time')
    return False
sys.set_lazy_imports_filter(allow)
lazy import sys as early
lazy import time as timed
lazy import fractions as deferred
lazy from fractions import Fraction as chosen
print(sys.get_lazy_imports_filter() is allow,early is sys,timed.__name__)
print(events)
print(isinstance(globals()['deferred'],types.LazyImportType),repr(globals()['chosen']))
print('fractions' in sys.lazy_modules,'fractions.Fraction' in sys.lazy_modules)
print(types.LazyImportType.resolve(globals()['deferred']).__name__,
      globals()['deferred'].resolve() is sys.modules['fractions'])
print(types.LazyImportType.resolve.__objclass__ is types.LazyImportType)
print(chosen(2,4),deferred.Fraction is chosen)
print('fractions' in sys.lazy_modules,'fractions.Fraction' in sys.lazy_modules)
events.clear()
__lazy_modules__={'math','time'}
import time as clock
import math as maths
try:
    import math
except ImportError:
    print('missing')
def local():
    import time
    return time
print(clock is local(), maths is math,events)
del __lazy_modules__
events.clear()
sys.set_lazy_imports('all')
import sys as early2
from math import pi, sqrt as root
sys.set_lazy_imports('normal')
print(events,early2 is sys,root(9))
sys.set_lazy_imports_filter(None)
for bad in [lambda:sys.set_lazy_imports(3),lambda:sys.set_lazy_imports('no'),lambda:sys.set_lazy_imports_filter(False)]:
    try: bad()
    except Exception as e: print(type(e).__name__,e)

