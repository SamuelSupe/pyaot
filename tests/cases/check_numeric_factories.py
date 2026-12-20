class Z:
    def __complex__(self):return 4+1j
class I:
    def __index__(self):return 2
print(float.__getformat__('double'),float.__getformat__('float'))
print(float.from_number(I()),complex.from_number(I()),complex.from_number(Z()))
for func in (float.from_number,complex.from_number):
    try:print(func('1'))
    except TypeError:print('type')
try:float.__getformat__('imaginary')
except ValueError:print('format')
