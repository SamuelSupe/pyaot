"""PyAOT delivery policy for a periodic callback longer than its interval."""
import signal
import time


def exercise(cancel):
    events = []

    def handle(signum, frame):
        if not events:
            events.append("start")
            # Several ticks must be coalesced while this callback sleeps.
            time.sleep(0.05)
            assert events == ["start"], events
            events.append("send")
            signal.raise_signal(signum)
            assert events[-1] == "explicit", events
            if cancel:
                signal.setitimer(signal.ITIMER_REAL, 0)
            events.append("return")
        elif events[-1] == "send":
            events.append("explicit")
        else:
            signal.setitimer(signal.ITIMER_REAL, 0)
            assert not cancel and events[-1] == "return", events
            events.append("repeat")

    saved = signal.signal(signal.SIGALRM, handle)
    try:
        signal.setitimer(signal.ITIMER_REAL, 0.01, 0.01)
        while not events or (not cancel and events[-1] != "repeat"):
            time.sleep(0.02)
        assert signal.getitimer(signal.ITIMER_REAL) == (0.0, 0.0)
        print(*events)
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, saved)


exercise(True)
exercise(False)
