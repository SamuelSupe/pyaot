from . import b
b.tries += 1
print('a', b.tries)
if b.tries == 1:
    raise RuntimeError('try again')
value = b.tries * 21
