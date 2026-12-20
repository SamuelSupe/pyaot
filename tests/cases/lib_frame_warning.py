import warnings, sys, types
def inner():
    here = sys._getframe()
    print(here.f_code is inner.__code__, here.f_back.f_code.co_name)
    print(here.f_back.f_locals["n"], here.f_globals is globals())
    print(isinstance(here, types.FrameType), sys.version_info.major, sys.version_info[:2])
def outer(n):
    inner()
outer(5)
with warnings.catch_warnings(record=True) as seen:
    warnings.simplefilter("always")
    warnings.warn("check", RuntimeWarning)
    print(len(seen), str(seen[0].message), seen[0].category.__name__, seen[0].lineno)
with warnings.catch_warnings():
    warnings.simplefilter("error", UserWarning)
    try:
        warnings.warn("fatal")
    except UserWarning as e:
        print(str(e))
