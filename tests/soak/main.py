"""Consume identical batches in a single process and check every iteration."""
import gc
import sys
import time

class Node:
    def __init__(self, n):
        self.payload = [n, n * n]
        self.next = self

def gen(n):
    try:
        for i in range(n):
            yield Node(i)
    finally:
        pass

def batch():
    total = sum(node.payload[1] for node in gen(64))
    assert total == 85344, total
    for n in range(4):
        try:
            import failed
        except ValueError as e:
            assert e.args == ('try again',)
        else:
            raise AssertionError('failed import was cached')
        assert 'failed' not in sys.modules
    with open('input.txt', encoding='utf-8') as f:
        assert f.read() == '原生执行\n'
    assert f.closed
    return total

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
    print('start', baseline, flush=True)
    while True:
        active = check()
        assert active == baseline, (baseline, active)
        count += 1
        now = time.monotonic()
        if now - last >= 30:
            print('sample', count, round(now - start, 3), active, flush=True)
            last = now
        if now - start >= seconds:
            print('ok', count, round(now - start, 3), active, flush=True)
            return
        time.sleep(0.01)

main(float(sys.argv[1]))
