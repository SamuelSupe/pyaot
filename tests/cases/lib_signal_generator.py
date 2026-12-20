"""Signals must interrupt a generator even without a new source line."""
import signal

class Alarm(Exception):
    pass

def interrupt(sig, frame):
    raise Alarm

saved = signal.signal(signal.SIGALRM, interrupt)
try:
    for predicate in (True, False):
        stream = (i for i in range(10**9) if predicate)
        try:
            signal.setitimer(signal.ITIMER_REAL, 0.02)
            sum(stream)
        except Alarm:
            print("interrupted", predicate)
        finally:
            signal.setitimer(signal.ITIMER_REAL, 0)
            stream.close()
finally:
    signal.signal(signal.SIGALRM, saved)
print("restored", signal.getsignal(signal.SIGALRM) == saved)
