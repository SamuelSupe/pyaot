import sys
items=[]
def fn(data):
    x=len(data)
    try: max([])
    except ValueError: pass
    return x
def hook(frame,event,arg):
    if frame.f_code.co_name == 'fn':
        items.append((event,getattr(arg,'__name__',arg)))
sys.setprofile(hook)
try: print(sys.getprofile() is hook, fn('hello'))
finally: sys.setprofile(None)
print(sys.getprofile(),items)

