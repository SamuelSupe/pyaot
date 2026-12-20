def child():
    try:
        value = yield 1
        yield value + 1
    except KeyError as e:
        print('handled', e.args)
    finally:
        print('inner')
    return 'done'

def parent():
    try:
        result = yield from child()
        print(result)
        return 123
    finally:
        print('outer')

it = parent()
print(next(it), it.send(12))
try:
    it.throw(KeyError('why'))
except StopIteration as e:
    print('return:', e.value)
it = parent()
print(next(it))
it.close()
