"""Long running correctness and retention gate for object lifetimes and I/O."""
import gc
import sys
import time
from weakref import ref

events = []
survivors = []


class Node:
    def __init__(self, n):
        self.payload = [n, n * n]
        self.next = self


class Once:
    def __del__(self):
        events.append("resurrect")
        survivors.append(self)


def cleared(handle):
    assert handle() is None
    events.append("weak")


def source(n):
    try:
        for i in range(n):
            yield Node(i)
    finally:
        events.append("close")


def counter(v):
    def add(n):
        nonlocal v
        v += n
        return v
    return add


def batch():
    events.clear()
    total = sum(node.payload[1] for node in source(64))
    assert total == 85344, total
    for _ in range(4):
        try:
            import failed
        except ValueError as error:
            assert error.args == ("try again",)
        else:
            raise AssertionError("failed import was cached")
        assert "failed" not in sys.modules
    with open("input.txt", encoding="utf-8") as f:
        assert f.read() == "原生执行\n"
    assert f.closed
    read = counter(total)
    assert read(4) == 85348 and read(-4) == total
    obj = Once()
    obj.peer = obj
    weak = ref(obj, cleared)
    del obj
    gc.collect()
    assert weak() is None and len(survivors) == 1
    assert survivors[0] is survivors[0].peer and gc.is_finalized(survivors[0])
    watch = ref(survivors[0], cleared)
    survivors.clear()
    gc.collect()
    assert watch() is None
    for item in source(4):
        assert item.payload == [0, 0]
        break
    assert events == ["close", "weak", "resurrect", "weak", "close"], events


def check():
    batch()
    gc.collect()
    return gc.get_count()[0]


def main(seconds):
    start = time.monotonic()
    last = start
    for _ in range(10):
        check()
    baseline = check()
    count = 0
    print("start", baseline, flush=True)
    while True:
        active = check()
        assert active == baseline, (baseline, active)
        count += 1
        now = time.monotonic()
        if now - last >= 30:
            print("sample", count, round(now - start, 3), active, flush=True)
            last = now
        if now - start >= seconds:
            print("ok", count, round(now - start, 3), active, flush=True)
            return
        time.sleep(0.01)


main(float(sys.argv[1]))
