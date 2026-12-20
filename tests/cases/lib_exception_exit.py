import sys, atexit

mode = sys.argv[1]
def hook(kind, error, tb):
    print("hook", kind.__name__, error.args, sys.exception(), tb is error.__traceback__)
    print("last", sys.last_type is kind, sys.last_exc is error, sys.last_value is error,
          tb is sys.last_traceback, tb.tb_frame.f_code.co_name, tb.tb_next.tb_frame.f_code.co_name)
    if mode == 'exit':
        sys.exit(9)
def audit(event, args):
    if event == 'sys.excepthook':
        print("audit", args[0] is hook, args[2] is sys.last_exc)
        if mode == 'silence':
            raise RuntimeError('suppress hook')
        if mode == 'warn':
            raise ValueError('audit')
def report(arg):
    print("report", arg.err_msg, type(arg.exc_value).__name__, arg.object is None)
@atexit.register
def cleanup():
    print("after", repr(sys.last_exc), sys.is_finalizing())

sys.excepthook = hook
sys.unraisablehook = report
sys.addaudithook(audit)
def fail():
    raise KeyError("missing")
fail()
