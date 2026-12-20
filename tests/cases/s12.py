class Manager:
    def __init__(self, suppress):
        self.suppress = suppress
    def __enter__(self):
        print('entered')
        return [1]
    def __exit__(self, t, value, tb):
        print('exit', t.__name__, tb is not None)
        return self.suppress

for flag in [False, True]:
    try:
        with Manager(flag) as (x, y):
            print('unexpected')
        print('ok')
    except ValueError:
        print('caught')
