import signal, os
mask = {signal.SIGUSR1}
before = signal.pthread_sigmask(signal.SIG_BLOCK, mask)
try:
    signal.raise_signal(signal.SIGUSR1)
    print(signal.SIGUSR1 in signal.sigpending())
    print(signal.sigwait(mask) == signal.SIGUSR1, signal.SIGUSR1 in signal.sigpending())
    print(signal.sigtimedwait(mask, 0.001))
    for timed in (True, False):
        os.kill(os.getpid(), signal.SIGUSR1)
        info = signal.sigtimedwait(mask, 0.5) if timed else signal.sigwaitinfo(mask)
        print(type(info).__name__, info.si_signo == signal.SIGUSR1, info.si_pid == os.getpid(), info.si_uid == os.getuid(), len(info))
finally:
    signal.pthread_sigmask(signal.SIG_SETMASK, before)
