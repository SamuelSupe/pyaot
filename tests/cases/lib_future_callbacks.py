from concurrent.futures import Future, wait, as_completed, CancelledError, TimeoutError
done = []
a = Future()
a.add_done_callback(lambda f: done.append(f.result() + 1))
print(a.running(), a.done(), a.set_running_or_notify_cancel())
a.set_result(12)
a.add_done_callback(lambda f: done.append(f.result() - 1))
b = Future()
b.set_exception(ValueError("bad"))
c = Future()
print(c.cancel(), c.set_running_or_notify_cancel())
for f in (a, b, c):
    try: print(f.result())
    except (ValueError, CancelledError) as e: print(type(e).__name__, str(e))
print(done, len(wait([a, b, c]).done), len(list(as_completed([a,b,c]))))
try: Future().result(0)
except TimeoutError: print('pending')

