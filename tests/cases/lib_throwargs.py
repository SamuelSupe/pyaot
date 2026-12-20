import warnings
def gen():
    try:
        yield 1
    except Exception as error:
        yield type(error).__name__, len(error.args)
class Invalid(Exception):
    def __new__(cls): return cls
class Broken(Exception):
    def __init__(self): raise KeyError('x')
for args in [(Invalid,), (Broken,), (ValueError,(1,2)), (KeyError,KeyError(1),None)]:
    it=gen()
    next(it)
    with warnings.catch_warnings(record=True) as notices:
        warnings.simplefilter('always')
        print(it.throw(*args),len(notices))
    it.close()
try: raise Invalid from None
except TypeError: print("invalid exception")

