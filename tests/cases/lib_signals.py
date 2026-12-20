import os, signal, _thread, threading

print(signal.SIGUSR1 in signal.valid_signals(), signal.SIGRTMAX in signal.valid_signals())
print(signal.getsignal(signal.SIGINT) is signal.default_int_handler)
events = []
def handle(number, frame):
    events.append((number == signal.SIGUSR1, frame is not None))

old = signal.signal(signal.SIGUSR1, handle)
try:
    read, write = os.pipe()
    try:
        try:
            signal.set_wakeup_fd(write)
        except ValueError as exc:
            print(type(exc).__name__)
        os.set_blocking(write, False)
        previous = signal.set_wakeup_fd(write)
        try:
            os.kill(os.getpid(), signal.SIGUSR1)
            signal.raise_signal(signal.SIGUSR1)
            signal.pthread_kill(threading.get_ident(), signal.SIGUSR1)
            _thread.interrupt_main(signal.SIGUSR1)
            print(signal.getsignal(signal.SIGUSR1) is handle, events)
            print(os.read(read, 10) == bytes([signal.SIGUSR1])*4)
        finally:
            print(signal.set_wakeup_fd(previous) == write)
    finally:
        os.close(read)
        os.close(write)
    print(signal.signal(signal.SIGUSR1, signal.SIG_IGN) is handle)
    _thread.interrupt_main(signal.SIGUSR1)
    print(len(events))
finally:
    signal.signal(signal.SIGUSR1, old)
for invalid in (0, -1, signal.NSIG):
    try:
        signal.getsignal(invalid)
    except ValueError as exc:
        print(type(exc).__name__)
