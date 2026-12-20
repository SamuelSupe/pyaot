from types import ModuleType
import sys
import annotationlib

log = []
def note():
    log.append(1)
    return int
def snapshot():
    print("__annotations__" in globals(), len(log))

x: note() = 1
m = sys.modules[__name__]
snapshot()
try:
    print(__annotations__)
except NameError:
    print("unbound")
print(m.__annotations__, m.__annotations__ is m.__annotations__)
snapshot()
print(annotationlib.get_annotations(m))

n = ModuleType("demo")
n.__annotate__ = lambda fmt: {"a": list[str]}
print(n.__annotations__)
n.__annotate__ = lambda fmt: {"b": str}
print("__annotations__" in vars(n), n.__annotations__)
n.__annotations__ = {1: 2}
print("__annotate__" in vars(n), n.__annotations__)
del n.__annotations__
print(n.__annotations__)
try:
    n.__annotate__ = 12
except TypeError as exc:
    print(type(exc).__name__)
try:
    del n.__annotate__
except TypeError as exc:
    print(type(exc).__name__)
