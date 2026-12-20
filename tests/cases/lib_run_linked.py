import runpy
import sys

before = sys.argv[0]
initial = {'initial': 4, '__name__': 'ignored'}
one = runpy.run_module("runpkg.worker", initial)
print(one['info'], one['result'], one['Record'].__module__, one['__doc__'])
two = runpy.run_module("runpkg.worker", {'initial': 6}, run_name='other', alter_sys=True)
print(two['info'], two['name'](), two['Record'].__module__, two['result'])
print(initial, 'other' in sys.modules, 'runpkg.worker' in sys.modules, before == sys.argv[0])
old = sys.modules['__main__']
try:
    runpy.run_module('runpkg.worker', {'initial': -1}, '__main__', True)
except ValueError as exc:
    print(exc, old is sys.modules['__main__'], before == sys.argv[0])
print(runpy.run_module('runpkg')['value'])
standalone = runpy.run_path('runpkg/standalone.py', {'scale': 7}, run_name='alias.module')
print(standalone['result'], 'alias.module' in sys.modules, sys.argv[0] == before)
try:
    runpy.run_module('unknown_package_runpy')
except ImportError as exc:
    print(type(exc).__name__, exc.name)
