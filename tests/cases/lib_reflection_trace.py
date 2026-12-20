import inspect
def caller():
    return broken(0)
def broken(n):
    return 15 // n
try:
    caller()
except ZeroDivisionError as exc:
    tb = exc.__traceback__
    print(inspect.istraceback(tb), inspect.isframe(tb.tb_frame))
    print([(row.function, row.lineno, row.positions.lineno) for row in inspect.trace(0)])
    leaf = tb.tb_next.tb_next
    frame = inspect.getframeinfo(leaf,0)
    print(frame.function, frame.lineno, frame.index, frame.code_context)
    print(leaf.tb_frame.f_code is broken.__code__, leaf.tb_frame.f_locals['n'])
print(inspect.trace(0))

