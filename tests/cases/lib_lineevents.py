import sys
events=[]
def work(n):
    total = 0
    for i in range(n):
        total += i
    if total == 0:
        return -1
    return total
def report(frame,event,arg):
    if frame.f_code is work.__code__:
        events.append((event,frame.f_lineno-work.__code__.co_firstlineno,frame.f_locals.get("total"),arg))
        return report
sys.settrace(report)
try:
    print(sys.gettrace() is report, work(4),work(0))
finally:
    sys.settrace(None)
print(events,sys.gettrace())

