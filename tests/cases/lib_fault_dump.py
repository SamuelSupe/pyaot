import faulthandler, os, signal, tempfile, time

def snapshot(out):
    faulthandler.dump_traceback(file=out, all_threads=False)

def interrupt(out):
    signal.raise_signal(signal.SIGUSR1)

def check(out, label):
    out.seek(0)
    found = label in out.read()
    out.seek(0)
    out.truncate()
    return found

with tempfile.TemporaryFile('w+b') as out:
    faulthandler.enable(out, c_stack=False)
    print(faulthandler.is_enabled(), faulthandler.disable(), faulthandler.disable())
    snapshot(out)
    print(check(out, b'in snapshot'))
    seen = []
    before = signal.signal(signal.SIGUSR1, lambda n, f: seen.append(n))
    try:
        faulthandler.register(signal.SIGUSR1, out.fileno(), chain=True)
        interrupt(out)
        print(check(out, b'in interrupt'), len(seen))
        print(faulthandler.unregister(signal.SIGUSR1), faulthandler.unregister(signal.SIGUSR1))
        interrupt(out)
        print(len(seen))
    finally:
        signal.signal(signal.SIGUSR1, before)
    faulthandler.dump_traceback_later(30, file=out)
    faulthandler.cancel_dump_traceback_later()
    print(os.fstat(out.fileno()).st_size == 0)
    faulthandler.dump_traceback_later(0.01, file=out)
    deadline = time.monotonic() + 3
    while not os.fstat(out.fileno()).st_size and time.monotonic() < deadline:
        time.sleep(.01)
    faulthandler.cancel_dump_traceback_later()
    print(check(out, b'Timeout'))
