import sys
events=[]
def produce(n):
    for x in range(n):
        yield x
    return "done"
def hook(frame,event,arg):
    if frame.f_code.co_name == "produce":
        events.append((event, arg))
        frame.f_trace_lines = False
        return hook
sys.settrace(hook)
try: print(list(produce(3)))
finally: sys.settrace(None)
print(events)

