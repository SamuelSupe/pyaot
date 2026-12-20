"""Stop a process inside a queue transaction and exercise the other end."""
import multiprocessing as mp
import os
from queue import Empty, Full
import signal
import time


def hold(queue, report, write):
    # Hold the transaction open after data reached the file but before
    # committing the new cursor. No timing assumption about the parent.
    target = queue._file.fileno()
    transfer = os.pwrite if write else os.pread

    def stop(fd, *args):
        result = transfer(fd, *args)
        if fd == target:
            report.send("entered")
            signal.pause()
            raise AssertionError("interrupted worker returned")
        return result

    if write:
        os.pwrite = stop
        queue.put(b"x" * 100000)
    else:
        os.pread = stop
        queue.get()


def busy(operation, expected, timed=False):
    start = time.monotonic()
    try:
        operation()
    except expected:
        elapsed = time.monotonic() - start
        if timed:
            assert elapsed >= 0.02
        assert elapsed < 3
    else:
        raise AssertionError("concurrent queue access succeeded")


def watchdog(*args):
    raise TimeoutError("queue operation exceeded its bound")


def run(method, write):
    ctx = mp.get_context(method)
    items = ctx.Queue(3)
    items.put("published")
    report, worker = ctx.Pipe(False)
    child = ctx.Process(target=hold, args=(items, worker, write))
    child.start()
    worker.close()
    try:
        assert report.poll(15) and report.recv() == "entered"
        signal.alarm(5)
        busy(items.get_nowait, Empty)
        busy(lambda: items.get(timeout=0.04), Empty, True)
        busy(lambda: items.get(timeout=float("nan")), ValueError)
        busy(lambda: items.get(timeout=float("inf")), OverflowError)
        busy(lambda: items.put_nowait("lost"), Full)
        busy(lambda: items.put("lost", timeout=float("nan")), Full)
        busy(lambda: items.put("lost", timeout=0.04), Full, True)
    finally:
        signal.alarm(0)
        child.kill()
        child.join(10)
        report.close()
    assert child.exitcode == -signal.SIGKILL
    child.close()
    assert items.qsize() == 1 and items.get_nowait() == "published"
    assert items.empty() and items.qsize() == 0
    for i in range(3):
        items.put_nowait(i)
    assert items.full() and [items.get_nowait() for _ in range(3)] == [0, 1, 2]
    items.close()
    print(method, "writer" if write else "reader", "recovered")


if __name__ == "__main__":
    signal.signal(signal.SIGALRM, watchdog)
    for method in ("fork", "spawn", "forkserver"):
        for write in (True, False):
            run(method, write)
