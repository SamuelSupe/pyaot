class Flag:
    def __set_name__(self, owner, name):
        self.key = "_" + name

    def __get__(self, obj, cls):
        if obj is None:
            return self
        return getattr(obj, self.key, 0)

    def __set__(self, obj, value):
        setattr(obj, self.key, value + 1)

class Root:
    flag = Flag()
    def names(self):
        return ['root']

class Left(Root):
    def names(self):
        return ['left'] + super().names()

class Right(Root):
    def names(self):
        return ['right'] + super().names()

class Both(Left, Right):
    @property
    def twice(self):
        return 2 * self.flag
    @twice.setter
    def twice(self, x):
        self.flag = x // 2
    @classmethod
    def label(cls):
        return cls.__name__
    @staticmethod
    def tag(s):
        return s.upper()

b = Both()
b.flag = 6
print(b.names(), b.flag, b.twice, b.label(), Both.tag("ok"))
b.twice = 28
print(b.flag, [x.__name__ for x in Both.__mro__])
