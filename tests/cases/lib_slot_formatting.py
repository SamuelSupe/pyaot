from collections import UserString

class Right:
    def __rmod__(self, left):
        return 'reflected'
    def __str__(self):
        return 'as text'
    def __bytes__(self):
        return b'raw'
    def __repr__(self):
        return 'as repr'

class Template(str):
    pass

class Data(Template):
    def __rmod__(self, left):
        return f"{left}: override"

class Other(str):
    def __rmod__(self, left):
        return NotImplemented

class Payload(UserString):
    def __rmod__(self, other):
        return super().__rmod__(other)

class Custom(str):
    def __mod__(self, other):
        return NotImplemented

class Binary(bytes):
    def __rmod__(self, other):
        return b'override'

value = Right()
print('%s' % value, '%r' % value, Template('T:%s') % value)
print(b'%b' % value, bytearray(b'%r') % value, b'%b' % Binary(b'raw'))
print('%s' % Data('d'), Template('%s') % Data('d'), '%s' % Other('ok'))
print(Custom('%s') % value, UserString('ok=%s') % Payload('test'))

def g(a, b, c, /, x, y, *, z, v, w, t):
    return a

for args in [(), (1,), (1,2), (1,2,3), (1,2,3,4,5)]:
    try:
        g(*args)
    except TypeError as exc:
        print(exc)
