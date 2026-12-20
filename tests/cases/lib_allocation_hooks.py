class Meta(type):
    def __setattr__(cls, key, val):
        type.__setattr__(cls, key, val)

class Box(metaclass=Meta):
    __new__ = list.__new__

class Values(list):
    __new__ = object.__new__

print(type(Box()) is Box, Values([1, 2]))
Box.count = 3
print(Box.count)
for create, cls in [(Box.__new__, Box), (Values.__new__, Values)]:
    try:
        create(cls)
    except TypeError as error:
        print(type(error).__name__)

exc = ValueError("test")
fields = {"answer": 42}
exc.__dict__ = fields
print(exc.__dict__ is fields, exc.answer)
class MyExc(Exception): pass
try:
    raise MyExc("expected")
except MyExc as e:
    e.__dict__ = fields
    e.add_note("test")
    print(e.__dict__ is fields, e.__notes__)
