class Base:
    __slots__ = ('value', '__secret')
    def remember(self, value):
        self.__secret = value
        self.value = value + 4
class Child(Base):
    __slots__ = 'value'
    def recall(self): return self._Base__secret
obj = Child()
obj.remember(7)
print(hasattr(obj,'__dict__'),obj.value,obj.recall())
print(Child.value.__name__,type(Base.value).__name__,Base.value.__objclass__ is Base)
Base.value.__set__(obj, 5)
print(Base.value.__get__(obj, Child),obj.value)
del obj.value
print(hasattr(obj,'value'),Base.value.__get__(obj, Child))
for action in [lambda: setattr(obj, 'other', 5),lambda: vars(obj),lambda: delattr(obj,'value'), lambda: Child.value.__get__(Base())]:
    try: action()
    except Exception as e: print(type(e).__name__)
class WithDict(Base):
    __slots__ = ('__dict__','other')
o = WithDict()
o.other = 8
o.extra = 'x'
o.__dict__['other'] = 99
print(o.other, vars(o))
class Other:
    __slots__ = ('z',)
try:
    class Conflict(Base, Other): pass
except TypeError: print('layout')
try:
    class Bad:
        __slots__ = ('foo',)
        foo = True
except ValueError: print('conflict')
print(hasattr(object(), '__dict__'))
