import signal, time, select

class Alarm(Exception):
    pass

def alarm(sig, frame):
    raise Alarm(sig == signal.SIGALRM)

def count(n):
    while n > 0:
        n -= 1
    return n

original = signal.signal(signal.SIGALRM, alarm)
try:
    for f, args in [(count, (2_000_000_000,)), (time.sleep, (2,)), (select.select, ([], [], [], 2))]:
        try:
            signal.setitimer(signal.ITIMER_REAL, 0.02)
            f(*args)
        except Alarm as exc:
            print(type(exc).__name__, exc.args)
        finally:
            signal.setitimer(signal.ITIMER_REAL, 0)
    print(signal.getitimer(signal.ITIMER_REAL), signal.alarm(0))
    try:
        signal.setitimer(-1, 1)
    except signal.ItimerError as exc:
        print(type(exc).__name__, exc.errno)
finally:
    signal.signal(signal.SIGALRM, original)
