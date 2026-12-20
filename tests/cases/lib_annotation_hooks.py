from types import ModuleType

def f(): pass
def annotate(format):
    f.__annotations__ = {"x": int}
    return {"y": str}
f.__annotate__ = annotate
print(f.__annotations__, f.__annotate__)

class Hook:
    def __get__(self, obj, cls):
        return lambda format: {"owner": cls.__name__}

class C:
    x: float
    __annotate__ = Hook()

print(C.__annotate__(1), C.__annotations__)
del C.__annotations__
print(C.__annotations__, C.__annotate__)

class D:
    __annotations__ = {"declared": bool}

D.__annotations__ = {"set": int}
print(vars(D)["__annotations__"], D.__annotations__)
del D.__annotations__
print(D.__annotations__, D.__annotate__)

for obj in [f, C, ModuleType("sample")]:
    obj.__annotate__ = lambda fmt: 3
    try:
        obj.__annotations__
    except TypeError as exc:
        print(str(exc))
