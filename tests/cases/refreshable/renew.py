import importlib, sys
visits = globals().get('visits', 0) + 1
if visits > 1:
    assert importlib.reload(sys.modules[__name__]) is sys.modules[__name__]
if globals().get('fail'):
    raise RuntimeError("module setup")
def version():
    return visits
