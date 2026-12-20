class ApiError(ValueError):
    def __init__(self, code, detail):
        self.code = code
        super().__init__(f"[{code}] {detail}")
try:
    try:
        raise ApiError(403, "denied")
    except ApiError as original:
        print(str(original), repr(original), original.args, original.code)
        original.add_note("local")
        original.add_note("two")
        print(original.__notes__, original.__traceback__.tb_lineno)
        print(original.__traceback__ is original.__traceback__, original.__traceback__.tb_frame.f_code.co_name)
        raise RuntimeError("outer") from original
except RuntimeError as error:
    print(error.__cause__ is error.__context__, error.__suppress_context__)
    error.args = ["changed", 5]
    print(error.args, str(error), repr(error))
    error.__cause__ = None
    print(error.__cause__ is None, error.__suppress_context__)
    print(error.with_traceback(None) is error, error.__traceback__ is None)
try:
    ValueError().add_note(None)
except TypeError:
    print("notes must be text")

import inspect
for cls, key in ((ValueError, 'args'), (Exception, '__cause__'), (OSError, 'errno'),
                 (SyntaxError, 'lineno'), (StopIteration, 'value'), (ImportError, 'name')):
    field = inspect.getattr_static(cls, key)
    print(type(field).__name__, field.__objclass__.__name__, field.__name__)
    try:
        field.__get__(object(), object)
    except TypeError:
        print('wrong receiver')

exc = OSError(2, 'missing', 'example')
exc.__dict__ = {'filename': 'shadow', 'args': ('wrong',)}
print(exc.filename, exc.args, vars(exc))
OSError.filename.__set__(exc, 'other')
print(exc.filename, vars(exc))
del exc.filename
print(exc.filename, vars(exc))
for key, exc in [('characters_written', OSError()),
                 ('start', UnicodeDecodeError('ascii', b'x', 0, 1, 'bad'))]:
    for value in (None, -1, 1 << 80, True, 'delete', 'delete'):
        try:
            if value == 'delete':
                delattr(exc, key)
            else:
                setattr(exc, key, value)
            print(key, getattr(exc, key, 'missing'))
        except Exception as failure:
            print(key, type(failure).__name__)

class Ending:
    def __iter__(self):
        return self
    def __next__(self):
        result = StopIteration(32)
        result.args = (99,)
        raise result
def relay():
    yield (yield from Ending())
exc = SystemExit('kept')
exc.args = (7,)
print(next(relay()), exc.code)
