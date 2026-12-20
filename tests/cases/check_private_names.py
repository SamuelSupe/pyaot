class _Private:
    __scale = 3
    __text: str = 'secret'
    def __init__(self, __value: int = 7):
        self.__value = __value
    def __read(self):
        def nested():
            return self.__value * self.__scale
        return nested()
    def result(self):
        return self.__read(), [self.__value * x for x in range(self.__scale)]
    class Other:
        __scale = 4
        def val(self):
            return self.__scale
a = _Private()
print(a.result(), _Private(_Private__value=2).result())
print(a._Private__read(), a.Other().val(), hasattr(a,'__value'))
print(sorted(_Private.__annotations__), sorted(_Private.__init__.__annotations__))
