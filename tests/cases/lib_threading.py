import _thread
import contextlib
import io
import os
import signal
import sys
import threading as th

def result(f, *args):
    try:
        return f(*args)
    except (AttributeError, RuntimeError, TypeError, OverflowError, ValueError, StopIteration) as exc:
        return type(exc).__name__

class AsFloat:
    def __float__(self):
        return 0.0

class AsIndex:
    def __index__(self):
        return 1

for factory in (th.Lock, th.RLock):
    for args in ((False, 0), (False, -1), (True, -0.1), (True, float("nan")),
                 (True, float("inf")), (True, th.TIMEOUT_MAX + 1), (1, "1"),
                 (0, None), (1, AsIndex()), (1, AsFloat())):
        lock = factory()
        print(result(lock.acquire, *args), lock.locked())
    lock = factory()
    with lock as acquired:
        print(acquired, lock.acquire(False), lock.locked())
    print(lock.locked())
    if lock.locked():
        lock.release()
l = _thread.allocate()
print(l.acquire_lock(False), l.locked_lock(), l.release_lock(), l.locked())
c = th.Condition()
print(result(c.wait, 0), result(c.notify))
with c:
    print(c.wait(0), c.wait(-1), c.wait_for(lambda: 'ready', 0), c.locked())
b = th.BoundedSemaphore(2)
print(b.acquire(False), b.acquire(), b.acquire(timeout=0), b.release(2), result(b.release))
print(th.Barrier(1).wait(0), th.active_count(), th.current_thread() is th.main_thread())

class Interrupted(Exception):
    pass

def interrupted():
    raise Interrupted()

def after_alarm(callback, action):
    def handler(*args):
        callback()
    original = signal.signal(signal.SIGALRM, handler)
    try:
        signal.setitimer(signal.ITIMER_REAL, 0.05)
        return action()
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, original)

l.acquire()
print(after_alarm(l.release, lambda: l.acquire(timeout=2)), l.locked())
l.release()
r = th.RLock()
condition = th.Condition(r)
def notify():
    # A heavily loaded machine may deliver the first signal before wait().
    if r.locked():
        signal.setitimer(signal.ITIMER_REAL, 0.025)
        return
    print('unlocked', not r.locked())
    with condition:
        condition.notify()
with r, condition:
    print('notified', after_alarm(notify, lambda: condition.wait(2)), r._recursion_count())
    try:
        after_alarm(interrupted, lambda: condition.wait(2))
    except Interrupted:
        print('interrupted', r._recursion_count())
print('restored', r.locked())
event = th.Event()
print(after_alarm(event.set, lambda: event.wait(2)), event.is_set())
event.clear()
print(event.wait(0))
sem = th.Semaphore(0)
print(after_alarm(sem.release, lambda: sem.acquire(timeout=2)), sem.acquire(False))

@th.synchronized_iterator
def echo():
    try:
        value = yield 'ready'
        yield value
    except ValueError:
        yield 'caught'
    finally:
        print('closed')

it = echo()
print(echo.__name__, iter(it) is it, next(it), it.send(17), it.throw(ValueError))
it.close()
plain = th.serialize_iterator(range(3))
print(result(plain.send, 1), list(plain), result(next, plain))
a, b = th.concurrent_tee(iter(range(6)))
print(next(a), next(b), next(b))
c, d = th.concurrent_tee(b)
print(list(c), next(d), list(a), list(d), list(b))
print(th.concurrent_tee(None, 0), result(th.concurrent_tee, (), -1))

timer = th.Timer(0, print, ['called'], {'end': '!\n'})
timer.run()
print(timer.finished.is_set())
timer = th.Timer(60, print, ['should not fire'])
timer.cancel()
timer.run()
print(timer.finished.is_set())
worker = th.Thread(target=print, name='worker', args=('direct',), daemon=True)
print(worker.name, worker.daemon, worker.is_alive(), worker.native_id, result(worker.join))
worker.run()
record = th.ExceptHookArgs((ValueError, ValueError('oops'), None, worker))
stream = io.StringIO()
with contextlib.redirect_stderr(stream):
    th.excepthook(record)
    th.excepthook(th.ExceptHookArgs((SystemExit, SystemExit(1), None, worker)))
print(record.exc_type.__name__, record.thread.name, stream.getvalue().splitlines())

for set_hook, set_all, get_hook, get_active in (
        (th.setprofile, th.setprofile_all_threads, th.getprofile, sys.getprofile),
        (th.settrace, th.settrace_all_threads, th.gettrace, sys.gettrace)):
    calls = []
    def probe():
        return 1
    def hook(frame, event, arg):
        if frame.f_code.co_name == 'probe' and event == 'call':
            calls.append(event)
        return hook
    set_hook(hook)
    print(get_hook() is hook, get_active() is None)
    set_all(hook)
    probe()
    set_all(None)
    print(get_hook(), get_active(), calls)

parent_tid = th.main_thread().native_id
pid = os.fork()
if pid == 0:
    current = th.main_thread().native_id
    os._exit(0 if current == th.get_native_id() == os.getpid() and current != parent_tid else 1)
print(parent_tid == th.get_native_id(), os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]))
