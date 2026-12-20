"""Exercise inherited UUID-v1 state as well as fresh process images."""
import multiprocessing as mp
import os
import uuid

COUNT = 2048
WORKERS = 4


def generate(conn, start):
    try:
        conn.send(os.getpid())
        if not start.wait(45):
            raise TimeoutError("UUID start barrier")
        packed = bytearray()
        last = -1
        for _ in range(COUNT):
            item = uuid.uuid1()
            assert item.version == 1 and item.variant == uuid.RFC_4122
            assert item.is_safe is uuid.SafeUUID.unsafe
            assert item.time > last
            last = item.time
            packed.extend(item.bytes)
        conn.send_bytes(packed)
    finally:
        conn.close()


def exercise(method, seen):
    ctx = mp.get_context(method)
    start = ctx.Event()
    children = []
    try:
        for _ in range(WORKERS):
            incoming, outgoing = ctx.Pipe(duplex=False)
            proc = ctx.Process(target=generate, args=(outgoing, start))
            proc.start()
            outgoing.close()
            children.append((proc, incoming))
        for proc, conn in children:
            assert conn.poll(45) and conn.recv() == proc.pid
        start.set()
        for proc, conn in children:
            assert conn.poll(45), (method, proc.pid)
            data = conn.recv_bytes()
            assert len(data) == COUNT * 16, (method, proc.pid, len(data))
            for index in range(0, len(data), 16):
                value = data[index:index + 16]
                if value in seen:
                    raise AssertionError((value.hex(), seen[value], (method, proc.pid, index // 16)))
                seen[value] = (method, proc.pid, index // 16)
            proc.join(10)
            assert proc.exitcode == 0, (method, proc.exitcode)
        print(method, WORKERS, COUNT * WORKERS, flush=True)
    finally:
        start.set()
        for proc, conn in children:
            conn.close()
            if proc.is_alive():
                proc.kill()
                proc.join()
            proc.close()


if __name__ == "__main__":
    # Seed the parent before fork so children inherit an initialized clock.
    first = uuid.uuid1()
    seen = {first.bytes: ("parent", os.getpid(), 0)}
    for method in ("fork", "spawn", "forkserver"):
        exercise(method, seen)
    assert not mp.active_children()
    print("unique", len(seen) - 1)
