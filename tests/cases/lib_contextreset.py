from contextlib import contextmanager, ExitStack
class Other(Exception): pass
@contextmanager
def cleared():
    try:
        yield
    except BaseException:
        value=Other("new")
        try:
            raise value
        finally:
            value.__context__=None
@contextmanager
def nested():
    with ExitStack() as stack:
        stack.enter_context(cleared())
        yield stack
for manager in [cleared,nested]:
    try:
        with manager():
            raise IndexError("old")
    except Other as e:
        print(e.__context__,e.__cause__,str(e))

