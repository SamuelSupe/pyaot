def f(kind):
    try:
        for i in range(3):
            try:
                if i == 0:
                    continue
                if kind == 'return':
                    return 42
                if kind == 'raise':
                    raise ValueError(kind)
                break
            finally:
                print('inner', i)
        return 1
    except ValueError as e:
        try:
            raise KeyError('nested') from e
        finally:
            print('nested')
    finally:
        print('outer')

for action in ('return', 'raise', 'break'):
    try:
        print('result', f(action))
    except KeyError as e:
        print(type(e).__name__, type(e.__cause__).__name__, e.__cause__)

def override():
    try:
        raise ValueError('fail')
    finally:
        return 99
print(override())
