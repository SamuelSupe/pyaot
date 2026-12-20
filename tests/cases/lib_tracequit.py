import sys
events=[]
def broken():
    raise LookupError("message")
def recover(x):
    try:
        broken()
    except LookupError as e:
        return x + 1
def reporter(f,e,a):
    if f.f_code.co_name in {"broken","recover"}:
        event=(f.f_code.co_name,e)
        if e=="exception": event+=(a[0].__name__,str(a[1]),a[2].tb_frame is f)
        if e=="return": event+=(a,)
        events.append(event)
    return reporter
sys.settrace(reporter)
try: print(recover(1))
finally: sys.settrace(None)
print(events)
def interrupt(f,event,arg):
    if f.f_code is recover.__code__ and event=="line":
        raise ValueError("stop")
    return interrupt
sys.settrace(interrupt)
try:
    recover(7)
except ValueError as exc:
    print(str(exc),sys.gettrace())
print(recover(8))

