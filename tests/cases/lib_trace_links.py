import sys, types, traceback, io, contextlib

def fail():
    try:
        3 / 0
    finally:
        pass

try:
    fail()
except Exception as inner:
    tail = inner.__traceback__.tb_next
    print(tail.tb_lineno - fail.__code__.co_firstlineno, tail.tb_frame.f_lineno - fail.__code__.co_firstlineno)
    t = types.TracebackType(tail, sys._getframe(), -1, 7)
    try:
        tail.tb_next = t
    except ValueError:
        print('cycle')
    try:
        raise RuntimeError('new').with_traceback(t)
    except RuntimeError as outer:
        print(outer.__traceback__.tb_next is t, t.tb_frame is sys._getframe())
        try:
            raise inner
        except Exception as last:
            print(last.__context__ is outer, outer.__context__ is None)
            with contextlib.redirect_stderr(io.StringIO()) as dest:
                sys.__excepthook__(*sys.exc_info())
            print(dest.getvalue().rstrip().splitlines()[-1])
t.tb_next = None
print(t.tb_lasti, t.tb_lineno, t.tb_next)
try:
    raise ValueError('wrapped')
except* ValueError as group:
    print(type(group).__name__, group.__traceback__ is not None, group.__context__)
    keep = []
    for i in range(6):
        if i & 1:
            continue
        if i >= 4:
            break
        keep.append(i)
    print(keep)
