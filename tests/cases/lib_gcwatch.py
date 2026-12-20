import sys, gc
old = sys.unraisablehook
notifications = []
def notify(event):
    notifications.append((event.exc_type.__name__, str(event.exc_value), event.exc_traceback is not None))
class Broken:
    def __del__(self): raise ValueError("closed")
sys.unraisablehook = notify
try:
    x = Broken()
    del x
    gc.collect()
finally:
    sys.unraisablehook = old
print(notifications)
gc.disable()
old_thresholds = gc.get_threshold()
gc.set_threshold(41, 7, 3)
print(gc.get_threshold())
events = []
def observe(phase, info):
    events.append((phase, info["generation"], info["uncollectable"] == 0))
gc.callbacks.append(observe)
try:
    gc.collect(2)
finally:
    gc.callbacks.remove(observe)
    gc.set_threshold(*old_thresholds)
    gc.enable()
print(events)

