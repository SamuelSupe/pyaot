import sys
for _ in range(2):
    try:
        import state_pkg.a
    except RuntimeError:
        print('retry', 'state_pkg.a' in sys.modules, 'state_pkg.b' in sys.modules)
print(state_pkg.a.value)
