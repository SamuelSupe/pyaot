"""Cancel a periodic timer from its callback without losing ordinary signals."""
import os
import signal


class Stopped(Exception):
    pass


def exercise(which, number):
    calls = []

    def handle(signum, frame):
        calls.append(signum == number)
        if len(calls) == 1:
            previous = signal.setitimer(which, 0)
            assert previous[1] > 0
            os.kill(os.getpid(), number)
            raise Stopped

    saved = signal.signal(number, handle)
    try:
        try:
            signal.setitimer(which, 0.01, 1.0)
            while True:
                sum(i * i for i in range(1000))
        except Stopped:
            assert calls == [True, True]
            assert signal.getitimer(which) == (0.0, 0.0)
        signal.raise_signal(number)
        print(calls, signal.getitimer(which))
    finally:
        signal.setitimer(which, 0)
        signal.signal(number, saved)


exercise(signal.ITIMER_REAL, signal.SIGALRM)
exercise(signal.ITIMER_VIRTUAL, signal.SIGVTALRM)
exercise(signal.ITIMER_PROF, signal.SIGPROF)


def replace_timer():
    events = []

    def handle(signum, frame):
        if not events:
            events.append("outer")
            signal.setitimer(signal.ITIMER_REAL, 0.01)
            while len(events) == 1:
                pass
            events.append("return")
        else:
            events.append("inner")

    saved = signal.signal(signal.SIGALRM, handle)
    try:
        signal.setitimer(signal.ITIMER_REAL, 0.01)
        while not events:
            pass
        print(events)
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, saved)


replace_timer()
