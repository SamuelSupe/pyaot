import sqlite3 as sql
import sys

class CallbackError(Exception):
    pass

def fail():
    raise CallbackError("callback")

def huge():
    return 1 << 80

def bad_type():
    return object()

def invalid_text():
    return "\udfff"

got = []
def capture(event):
    got.append((event.exc_type.__name__, event.exc_traceback is not None,
                'sqlite3 callback' in event.err_msg, event.object is None))

db = sql.connect(':memory:')
old = sys.unraisablehook
try:
    sys.unraisablehook = capture
    for trace in [False, True, False]:
        sql.enable_callback_tracebacks(trace)
        for f in [fail, huge, bad_type, invalid_text]:
            db.create_function('fault', 0, f)
            try:
                db.execute('select fault()')
            except Exception as e:
                print(type(e).__name__, str(e))
        print(got)
        got.clear()
finally:
    sys.unraisablehook = old
    sql.enable_callback_tracebacks(False)
    db.close()
