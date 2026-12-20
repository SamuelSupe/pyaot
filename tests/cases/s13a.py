def gen():
    try:
        raise ValueError('inner')
    except ValueError:
        yield 'paused'
        raise

g = gen()
print(next(g))
try:
    raise KeyError('outer')
except KeyError:
    try:
        next(g)
    except ValueError as e:
        print('inner', e)
    try:
        raise
    except KeyError as e:
        print('outer', e)
